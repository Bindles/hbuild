//! Shared build helper: build the worker crate and return a filled manifest + artifact path.

use hbuild_core::manifest::{host_abi, host_target, host_wire, AppConfig, GenManifest};
use hbuild_core::verify::sha256_file;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct BuiltWorker {
    pub manifest: GenManifest,
    pub artifact: PathBuf,
}

/// Build the app's worker (via `hotreload::CargoBuilder`) and fill a `GenManifest`.
pub fn build_worker(cfg: &AppConfig, release: bool) -> Result<BuiltWorker, String> {
    let mut builder = hotreload::CargoBuilder::new(&cfg.worker_manifest, &cfg.worker_package);
    if release {
        builder = builder.profile(hotreload::Profile::Release);
    }
    let artifact = builder
        .build()
        .map_err(|error| format!("build failed: {error}"))?;
    let sha256 = sha256_file(&artifact)?;
    let extension = artifact
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin")
        .to_string();
    let short = &sha256[..12.min(sha256.len())];
    let manifest = GenManifest {
        hbuild: 1,
        app: cfg.name.clone(),
        artifact: format!("{}-{short}.{extension}", cfg.name),
        size: std::fs::metadata(&artifact).map(|m| m.len()).unwrap_or(0),
        abi: host_abi(),
        wire: host_wire(),
        target: host_target(),
        commit: git_short_head(cfg),
        built_by: std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .ok(),
        built_at: hbuild_core::now_iso(),
        sha256,
    };
    Ok(BuiltWorker { manifest, artifact })
}

fn git_short_head(cfg: &AppConfig) -> Option<String> {
    let dir = cfg.worker_manifest.parent()?;
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}
