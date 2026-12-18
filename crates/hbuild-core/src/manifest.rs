//! App config (`hbuild.toml`) and generation manifest. SPEC 6.1, 6.2.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Parsed `hbuild.toml` from an app repo root. All paths are absolute after loading.
#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub name: String,
    pub worker_manifest: PathBuf,
    pub worker_package: String,
    pub watch: Vec<PathBuf>,
}

/// One offered generation (`inbox/manifest.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenManifest {
    pub hbuild: u32,
    pub app: String,
    pub sha256: String,
    pub artifact: String,
    pub size: u64,
    pub abi: String,
    pub wire: u32,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built_by: Option<String>,
    pub built_at: String,
}

/// Builder/receiver host target, e.g. `x86_64-windows`, `x86_64-linux`.
pub fn host_target() -> String {
    format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS)
}

/// The hotreload ABI magic as a hex string, e.g. `0x686f745f72656c01`.
pub fn host_abi() -> String {
    format!("{:#018x}", hotreload::ABI_FINGERPRINT)
}

/// The hotreload wire version this build speaks.
pub fn host_wire() -> u32 {
    hotreload::WIRE_VERSION
}

/// Find the app dir: `start` if it has `hbuild.toml`, else walk upward.
pub fn find_app_dir(start: &Path) -> Result<PathBuf, String> {
    let mut current = if start.is_absolute() {
        start.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("current dir: {e}"))?
            .join(start)
    };
    loop {
        if current.join("hbuild.toml").is_file() {
            return Ok(current);
        }
        if !current.pop() {
            break;
        }
    }
    Err(format!(
        "no hbuild.toml found in {} or any parent folder",
        start.display()
    ))
}

#[derive(Deserialize)]
struct RawToml {
    app: RawApp,
}

#[derive(Deserialize)]
struct RawApp {
    name: String,
    worker_manifest: String,
    worker_package: String,
    #[serde(default)]
    watch: Vec<String>,
}

fn resolve(dir: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    }
}

/// Load `<app_dir>/hbuild.toml` (walking upward from `app_dir`). `watch` defaults to
/// the worker `src/` dir next to the worker manifest, plus the worker manifest.
pub fn load_app_config(app_dir: &Path) -> Result<AppConfig, String> {
    let dir = find_app_dir(app_dir)?;
    let text = std::fs::read_to_string(dir.join("hbuild.toml"))
        .map_err(|e| format!("read {}/hbuild.toml: {e}", dir.display()))?;
    let raw: RawToml = toml::from_str(&text).map_err(|e| format!("parse hbuild.toml: {e}"))?;
    let worker_manifest = resolve(&dir, &raw.app.worker_manifest);
    let mut watch: Vec<PathBuf> = raw.app.watch.iter().map(|w| resolve(&dir, w)).collect();
    if watch.is_empty() {
        let src = worker_manifest.parent().unwrap_or(&dir).join("src");
        watch.push(src);
        watch.push(worker_manifest.clone());
    }
    Ok(AppConfig {
        name: raw.app.name,
        worker_manifest,
        worker_package: raw.app.worker_package,
        watch,
    })
}
