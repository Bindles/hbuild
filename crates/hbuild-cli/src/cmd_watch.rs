//! `hbuild watch`: build the worker, offer to the local inbox, watch for changes.
//! Contract: SPEC 6.6.

use crate::build::build_worker;
use crate::cmd_sync::{sync_once, SyncOutcome};
use hbuild_core::inbox::offer;
use hbuild_core::manifest::{find_app_dir, load_app_config, AppConfig};
use hbuild_core::status::read_status;
use hotreload::Watcher;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn run(
    app: Option<&str>,
    once: bool,
    repo: bool,
    poll_ms: u64,
    sync_poll_ms: u64,
    release: bool,
) -> Result<(), String> {
    let start = match app {
        Some(path) => PathBuf::from(path),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    let app_dir = find_app_dir(&start)?;
    let cfg = load_app_config(&app_dir)?;
    let mut last_offered = read_status(&cfg.name).and_then(|status| status.current);

    let initial = offer_once(&cfg, release, &mut last_offered);
    if once {
        return initial;
    }
    if let Err(error) = &initial {
        eprintln!("hbuild: {error}");
    }

    let mut watch_paths = cfg.watch.clone();
    if !watch_paths.contains(&cfg.worker_manifest) {
        watch_paths.push(cfg.worker_manifest.clone());
    }
    let watcher = Watcher::new(watch_paths.clone());
    let mut last = watcher.scan();
    let poll = Duration::from_millis(poll_ms.max(50));
    let sync_every = Duration::from_millis(sync_poll_ms.max(250));
    let mut last_sync = Instant::now();
    println!(
        "hbuild watch: app `{}` in {} ({} watched paths)",
        cfg.name,
        app_dir.display(),
        watch_paths.len()
    );

    loop {
        std::thread::sleep(poll);
        let fingerprint = watcher.scan();
        if fingerprint.hash() != last.hash() {
            last = fingerprint;
            println!("change detected ({} files)", last.files());
            if let Err(error) = offer_once(&cfg, release, &mut last_offered) {
                eprintln!("hbuild: {error}");
            }
        }
        if repo && last_sync.elapsed() >= sync_every {
            last_sync = Instant::now();
            match sync_once(&app_dir) {
                SyncOutcome::UpToDate => {}
                SyncOutcome::Pulled {
                    commit,
                    worker_changed,
                } => {
                    if worker_changed {
                        println!("pulled {commit} -> worker changed; rebuilding");
                        if let Err(error) = offer_once(&cfg, release, &mut last_offered) {
                            eprintln!("hbuild: {error}");
                        }
                    } else {
                        println!("pulled {commit} -> no worker change");
                    }
                }
                SyncOutcome::Error(error) => eprintln!("hbuild sync: {error}"),
            }
        }
    }
}

fn offer_once(
    cfg: &AppConfig,
    release: bool,
    last_offered: &mut Option<String>,
) -> Result<(), String> {
    let started = Instant::now();
    let built = match build_worker(cfg, release) {
        Ok(built) => built,
        Err(error) => {
            let first = error.lines().next().unwrap_or("build failed").to_string();
            eprintln!("build failed (kept previous): {first}");
            return Err(error);
        }
    };
    let mut manifest = built.manifest;
    let short = manifest.sha256[..12.min(manifest.sha256.len())].to_string();
    if last_offered.as_deref() == Some(manifest.sha256.as_str()) {
        println!("unchanged {short}");
        return Ok(());
    }
    offer(&cfg.name, &mut manifest, &built.artifact)?;
    *last_offered = Some(manifest.sha256.clone());
    println!(
        "gen {short} {} offered in {} ms",
        manifest.target,
        started.elapsed().as_millis()
    );
    Ok(())
}
