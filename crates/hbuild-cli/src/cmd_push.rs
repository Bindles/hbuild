//! `hbuild push`: send a built worker generation to another inbox (lane 2, dir transport).
//! Contract: SPEC 6.6, 6.7.

use crate::build::build_worker;
use crate::transport::{DirTransport, Transport};
use hbuild_core::manifest::{
    find_app_dir, host_abi, host_target, host_wire, load_app_config, GenManifest,
};
use hbuild_core::verify::sha256_file;
use std::path::{Path, PathBuf};

/// Build the worker if `artifact` is None, then send manifest + artifact to `to`
/// (the receiver's inbox dir) through `transport::DirTransport`.
pub fn run(
    to: &Path,
    app: Option<&str>,
    artifact: Option<&Path>,
    release: bool,
) -> Result<(), String> {
    let start = match app {
        Some(path) => PathBuf::from(path),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    let app_dir = find_app_dir(&start)?;
    let cfg = load_app_config(&app_dir)?;

    let (mut manifest, artifact_path) = match artifact {
        Some(path) => {
            if !path.is_file() {
                return Err(format!("artifact not found: {}", path.display()));
            }
            let sha256 = sha256_file(path)?;
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("bin")
                .to_string();
            let short = &sha256[..12.min(sha256.len())];
            let manifest = GenManifest {
                hbuild: 1,
                app: cfg.name.clone(),
                artifact: format!("{}-{short}.{extension}", cfg.name),
                size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
                abi: host_abi(),
                wire: host_wire(),
                target: host_target(),
                commit: None,
                built_by: std::env::var("USERNAME")
                    .or_else(|_| std::env::var("USER"))
                    .ok(),
                built_at: hbuild_core::now_iso(),
                sha256,
            };
            (manifest, path.to_path_buf())
        }
        None => {
            let built = build_worker(&cfg, release)?;
            (built.manifest, built.artifact)
        }
    };

    let short = manifest.sha256[..12.min(manifest.sha256.len())].to_string();
    DirTransport.send(to, &mut manifest, &artifact_path)?;
    println!("pushed gen {short} {} -> {}", manifest.target, to.display());
    Ok(())
}
