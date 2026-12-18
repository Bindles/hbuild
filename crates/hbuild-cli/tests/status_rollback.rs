//! `hbuild status` / `hbuild rollback` against a real Receiver with two fixture generations.

use hbuild_cli::cmd_status;
use hbuild_core::inbox::{inbox_dir, offer_into};
use hbuild_core::manifest::{host_abi, host_target, host_wire, GenManifest};
use hbuild_core::receiver::{Event, Receiver};
use std::path::PathBuf;

fn tmp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "hbuild-status-{name}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn manifest(app: &str) -> GenManifest {
    GenManifest {
        hbuild: 1,
        app: app.to_string(),
        artifact: String::new(),
        size: 0,
        abi: host_abi(),
        wire: host_wire(),
        target: host_target(),
        commit: None,
        built_by: None,
        built_at: hbuild_core::now_iso(),
        sha256: String::new(),
    }
}

#[test]
fn status_and_rollback_through_receiver() {
    let root = tmp_dir("receiver");
    let home = root.join("home");
    std::env::set_var("HBUILD_HOME", &home);

    // Build the tiny hotreload-only fixture worker once.
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-worker");
    let built = hotreload::CargoBuilder::new(fixture.join("Cargo.toml"), "hbuild-mini-worker")
        .build()
        .expect("build mini-worker fixture");

    // App repo dir with hbuild.toml so `--app DIR` resolves the app name.
    let app_dir = root.join("app");
    std::fs::create_dir_all(&app_dir).unwrap();
    std::fs::write(
        app_dir.join("hbuild.toml"),
        "[app]\nname = \"statusapp\"\nworker_manifest = \"worker/Cargo.toml\"\nworker_package = \"statusapp-worker\"\n",
    )
    .unwrap();

    // Generation A = fixture dll; generation B = same dll + trailing bytes (new sha, still loads).
    let bytes = std::fs::read(&built).unwrap();
    let file_name = built.file_name().unwrap();
    let art_a = root.join("art").join("a").join(file_name);
    std::fs::create_dir_all(art_a.parent().unwrap()).unwrap();
    std::fs::write(&art_a, &bytes).unwrap();
    let art_b = root.join("art").join("b").join(file_name);
    std::fs::create_dir_all(art_b.parent().unwrap()).unwrap();
    let mut bytes_b = bytes.clone();
    bytes_b.extend_from_slice(b"hbuild-gen-b");
    std::fs::write(&art_b, &bytes_b).unwrap();

    let inbox = inbox_dir("statusapp");
    let mut man_a = manifest("statusapp");
    offer_into(&inbox, &mut man_a, &art_a).unwrap();
    let sha_a = man_a.sha256.clone();
    let mut receiver = Receiver::open("statusapp");
    assert_eq!(receiver.generation(), 1);
    assert_eq!(receiver.current().unwrap().sha256, sha_a);

    let mut man_b = manifest("statusapp");
    offer_into(&inbox, &mut man_b, &art_b).unwrap();
    let sha_b = man_b.sha256.clone();
    assert_ne!(sha_a, sha_b);
    match receiver.poll() {
        Some(Event::Swapped { generation, sha256 }) => {
            assert_eq!(generation, 2);
            assert_eq!(sha256, sha_b);
        }
        other => panic!("expected Swapped, got {other:?}"),
    }
    assert_eq!(receiver.current().unwrap().sha256, sha_b);
    assert_eq!(receiver.previous().unwrap().sha256, sha_a);

    // Human status shows generation, state and hash; --json equals status.json.
    let text = cmd_status::status(app_dir.to_str(), false).expect("status text");
    assert!(text.contains("generation 2"), "{text}");
    assert!(text.contains("serving"), "{text}");
    assert!(text.contains(&sha_b[..12]), "{text}");
    let json = cmd_status::status(app_dir.to_str(), true).expect("status json");
    let on_disk = std::fs::read_to_string(home.join("statusapp").join("status.json")).unwrap();
    assert_eq!(json.trim(), on_disk.trim());
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["generation"], 2);
    assert_eq!(parsed["current"], sha_b.as_str());

    // rollback -> rollback.req -> next poll rolls back to A.
    cmd_status::rollback(app_dir.to_str()).expect("rollback");
    assert!(inbox.join("rollback.req").is_file());
    match receiver.poll() {
        Some(Event::RolledBack { generation, sha256 }) => {
            assert_eq!(generation, 3);
            assert_eq!(sha256, sha_a);
        }
        other => panic!("expected RolledBack, got {other:?}"),
    }
    assert_eq!(receiver.current().unwrap().sha256, sha_a);
    assert_eq!(receiver.previous().unwrap().sha256, sha_b);
    assert!(!inbox.join("rollback.req").is_file());
    let text = cmd_status::status(app_dir.to_str(), false).unwrap();
    assert!(text.contains("generation 3"), "{text}");
    assert!(text.contains(&sha_a[..12]), "{text}");

    // Rollback again -> back to B.
    cmd_status::rollback(app_dir.to_str()).unwrap();
    match receiver.poll() {
        Some(Event::RolledBack { generation, sha256 }) => {
            assert_eq!(generation, 4);
            assert_eq!(sha256, sha_b);
        }
        other => panic!("expected RolledBack, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&root);
}
