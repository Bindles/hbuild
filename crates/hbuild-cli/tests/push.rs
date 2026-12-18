//! L2 push tests: `hbuild push` fills a receiver inbox (build or --artifact), the Receiver
//! loads it, repeats are skipped, bad offers are rejected and the old generation keeps serving.

use hbuild_cli::cmd_push;
use hbuild_core::inbox::offer_into;
use hbuild_core::manifest::{host_abi, host_target, host_wire, GenManifest};
use hbuild_core::receiver::{Event, Receiver};
use hbuild_core::verify::sha256_file;
use std::path::{Path, PathBuf};

fn tmp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("hbuild-push-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn counter_app() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/counter")
}

fn write_manifest(inbox: &Path, manifest: &GenManifest) {
    std::fs::create_dir_all(inbox).unwrap();
    std::fs::write(
        inbox.join("manifest.json"),
        serde_json::to_string_pretty(manifest).unwrap(),
    )
    .unwrap();
}

#[test]
fn push_to_inbox_and_receiver_swaps() {
    let root = tmp_dir("e2e");
    let home = root.join("receiver-home");
    let inbox = home.join("counter").join("inbox");
    let app = counter_app();

    // 1) push with no --artifact builds the counter example and sends it to the receiver inbox.
    cmd_push::run(&inbox, app.to_str(), None, false).expect("push (build)");

    let manifest: GenManifest =
        serde_json::from_str(&std::fs::read_to_string(inbox.join("manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest.app, "counter");
    assert_eq!(manifest.target, host_target());
    assert_eq!(manifest.abi, host_abi());
    assert_eq!(manifest.wire, host_wire());
    assert!(
        manifest.artifact.starts_with("counter-"),
        "{}",
        manifest.artifact
    );
    let artifact = inbox.join(&manifest.artifact);
    assert_eq!(sha256_file(&artifact).unwrap(), manifest.sha256);
    assert_eq!(std::fs::metadata(&artifact).unwrap().len(), manifest.size);

    // 2) A Receiver in a fresh state dir loads the pushed generation from its own inbox.
    std::env::set_var("HBUILD_HOME", &home);
    let mut receiver = Receiver::open("counter");
    assert_eq!(receiver.generation(), 1);
    assert_eq!(receiver.current().unwrap().sha256, manifest.sha256);
    assert!(receiver.reloader().is_some(), "pushed cdylib must load");
    assert!(
        !inbox.join("manifest.json").exists(),
        "manifest is consumed"
    );
    let status = hbuild_core::status::read_status("counter").unwrap();
    assert_eq!(status.state, "serving");
    assert_eq!(status.generation, 1);

    // 3) The same sha offered again is skipped: no swap, generation unchanged.
    let mut again = manifest.clone();
    offer_into(&inbox, &mut again, &artifact).unwrap();
    assert_eq!(receiver.poll(), None);
    assert_eq!(receiver.generation(), 1);

    // 4) Wrong target -> rejected; the old generation keeps serving.
    let mut bad = manifest.clone();
    bad.target = "riscv64-linux".to_string();
    offer_into(&inbox, &mut bad, &artifact).unwrap();
    match receiver.poll() {
        Some(Event::Rejected { reason }) => assert!(reason.contains("target mismatch"), "{reason}"),
        other => panic!("expected Rejected, got {other:?}"),
    }
    assert_eq!(receiver.generation(), 1);
    assert_eq!(receiver.current().unwrap().sha256, manifest.sha256);

    // 5) Wrong abi -> rejected.
    let mut bad = manifest.clone();
    bad.abi = "0x0000000000000000".to_string();
    offer_into(&inbox, &mut bad, &artifact).unwrap();
    match receiver.poll() {
        Some(Event::Rejected { reason }) => assert!(reason.contains("abi mismatch"), "{reason}"),
        other => panic!("expected Rejected, got {other:?}"),
    }
    assert_eq!(receiver.generation(), 1);

    // 6) Manifest with a bad sha256 -> rejected.
    let mut bad = manifest.clone();
    bad.sha256 = "0".repeat(64);
    write_manifest(&inbox, &bad);
    match receiver.poll() {
        Some(Event::Rejected { reason }) => assert!(reason.contains("sha256 mismatch"), "{reason}"),
        other => panic!("expected Rejected, got {other:?}"),
    }
    assert_eq!(receiver.generation(), 1);
    assert_eq!(receiver.current().unwrap().sha256, manifest.sha256);

    // 7) push --artifact does not build; a bad target path is an Err.
    let inbox2 = root.join("inbox2");
    cmd_push::run(&inbox2, app.to_str(), Some(&artifact), false).expect("push artifact");
    assert!(inbox2.join("manifest.json").is_file());
    let blocker = root.join("blocker");
    std::fs::write(&blocker, "not a dir").unwrap();
    assert!(cmd_push::run(&blocker, app.to_str(), Some(&artifact), false).is_err());
    assert!(cmd_push::run(
        &inbox2,
        app.to_str(),
        Some(&root.join("missing.dll")),
        false
    )
    .is_err());

    let _ = std::fs::remove_dir_all(&root);
}
