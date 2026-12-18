//! L1 git lane tests: fast-forward pull + worker-change detection, and divergence = Error.
//! Uses a bare repo + two clones in the temp dir.

use hbuild_cli::cmd_sync::{sync_once, SyncOutcome};
use std::path::{Path, PathBuf};
use std::process::Command;

fn tmp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("hbuild-sync-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

fn commit_all(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", message]);
}

const APP_TOML: &str = "[app]\nname = \"syncapp\"\nworker_manifest = \"worker/Cargo.toml\"\nworker_package = \"syncapp-worker\"\nwatch = [\"worker/src\"]\n";

/// Bare origin + seed commit + clones `a` and `b`.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let root = tmp_dir(name);
    let bare = root.join("origin.git");
    git(
        &root,
        &["init", "--bare", "-q", "-b", "main", bare.to_str().unwrap()],
    );
    let seed = root.join("seed");
    git(
        &root,
        &[
            "clone",
            "-q",
            bare.to_str().unwrap(),
            seed.to_str().unwrap(),
        ],
    );
    git(&seed, &["config", "user.name", "hbuild-test"]);
    git(&seed, &["config", "user.email", "hbuild-test@example.com"]);
    write(&seed.join("hbuild.toml"), APP_TOML);
    write(
        &seed.join("worker/Cargo.toml"),
        "[package]\nname = \"syncapp-worker\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(&seed.join("worker/src/lib.rs"), "pub fn v() -> u32 { 1 }\n");
    write(&seed.join("README.md"), "readme\n");
    commit_all(&seed, "init");
    git(&seed, &["push", "-q", "-u", "origin", "main"]);

    let a = root.join("a");
    let b = root.join("b");
    git(
        &root,
        &["clone", "-q", bare.to_str().unwrap(), a.to_str().unwrap()],
    );
    git(
        &root,
        &["clone", "-q", bare.to_str().unwrap(), b.to_str().unwrap()],
    );
    for clone in [&a, &b] {
        git(clone, &["config", "user.name", "hbuild-test"]);
        git(clone, &["config", "user.email", "hbuild-test@example.com"]);
    }
    (root, a, b)
}

#[test]
fn sync_fast_forward_and_worker_change_detection() {
    let (root, a, b) = setup("ff");

    // Nothing new.
    assert_eq!(sync_once(&b), SyncOutcome::UpToDate);

    // Edit worker on A -> B pulls and sees worker_changed.
    write(&a.join("worker/src/lib.rs"), "pub fn v() -> u32 { 2 }\n");
    commit_all(&a, "worker v2");
    let sha_a = git(&a, &["rev-parse", "HEAD"]);
    git(&a, &["push", "-q"]);
    match sync_once(&b) {
        SyncOutcome::Pulled {
            commit,
            worker_changed,
        } => {
            assert!(worker_changed, "worker edit must count");
            assert_eq!(commit, sha_a[..7.min(sha_a.len())].to_string());
        }
        other => panic!("expected Pulled, got {other:?}"),
    }
    assert!(std::fs::read_to_string(b.join("worker/src/lib.rs"))
        .unwrap()
        .contains("{ 2 }"));
    assert_eq!(sync_once(&b), SyncOutcome::UpToDate);

    // Edit a non-worker file on A -> B pulls, worker unchanged.
    write(&a.join("README.md"), "readme 2\n");
    commit_all(&a, "docs");
    git(&a, &["push", "-q"]);
    match sync_once(&b) {
        SyncOutcome::Pulled { worker_changed, .. } => {
            assert!(!worker_changed, "README is not watched")
        }
        other => panic!("expected Pulled, got {other:?}"),
    }

    // Edit worker on B -> A pulls.
    write(&b.join("worker/src/lib.rs"), "pub fn v() -> u32 { 3 }\n");
    commit_all(&b, "worker v3");
    git(&b, &["push", "-q"]);
    match sync_once(&a) {
        SyncOutcome::Pulled { worker_changed, .. } => assert!(worker_changed),
        other => panic!("expected Pulled, got {other:?}"),
    }

    // Editing the worker manifest counts as a worker change too.
    write(
        &a.join("worker/Cargo.toml"),
        "[package]\nname = \"syncapp-worker\"\nversion = \"0.1.1\"\nedition = \"2021\"\n",
    );
    commit_all(&a, "manifest");
    git(&a, &["push", "-q"]);
    match sync_once(&b) {
        SyncOutcome::Pulled { worker_changed, .. } => {
            assert!(worker_changed, "worker manifest edit must count")
        }
        other => panic!("expected Pulled, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sync_never_merges_diverged_branches() {
    let (root, a, b) = setup("diverge");

    // A pushes a docs change; B pulls it.
    write(&a.join("README.md"), "a1\n");
    commit_all(&a, "a1");
    git(&a, &["push", "-q"]);
    match sync_once(&b) {
        SyncOutcome::Pulled { worker_changed, .. } => assert!(!worker_changed),
        other => panic!("expected Pulled, got {other:?}"),
    }

    // B commits locally (not pushed) -> local ahead, not an error.
    write(&b.join("README.md"), "b1\n");
    commit_all(&b, "b1");
    assert_eq!(sync_once(&b), SyncOutcome::UpToDate);

    // A pushes another commit -> B's branch and upstream diverged.
    write(&a.join("README.md"), "a2\n");
    commit_all(&a, "a2");
    git(&a, &["push", "-q"]);
    match sync_once(&b) {
        SyncOutcome::Error(message) => assert!(message.contains("diverged"), "{message}"),
        other => panic!("expected Error, got {other:?}"),
    }
    // B's working tree was not touched.
    assert_eq!(
        std::fs::read_to_string(b.join("README.md")).unwrap(),
        "b1\n"
    );

    let _ = std::fs::remove_dir_all(&root);
}
