//! State dir, inbox paths and atomic offers. SPEC 5.

use crate::manifest::GenManifest;
use crate::verify::{sha256_file, valid_artifact_name};
use std::path::{Path, PathBuf};

/// `$HBUILD_HOME`, else Windows `%LOCALAPPDATA%/hbuild`,
/// else Linux `$XDG_STATE_HOME/hbuild` or `~/.local/state/hbuild`.
pub fn hbuild_home() -> PathBuf {
    if let Ok(value) = std::env::var("HBUILD_HOME") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(value) = std::env::var("LOCALAPPDATA") {
            if !value.is_empty() {
                return PathBuf::from(value).join("hbuild");
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(value) = std::env::var("XDG_STATE_HOME") {
            if !value.is_empty() {
                return PathBuf::from(value).join("hbuild");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join(".local/state/hbuild");
            }
        }
    }
    std::env::temp_dir().join("hbuild")
}

/// `<hbuild_home>/<app>`
pub fn app_state_dir(app: &str) -> PathBuf {
    hbuild_home().join(app)
}

/// `<app_state_dir>/inbox`
pub fn inbox_dir(app: &str) -> PathBuf {
    app_state_dir(app).join("inbox")
}

/// Offer into an explicit inbox dir: fill sha256/size (and artifact name when empty),
/// copy the artifact atomically (`<name>.tmp` -> `<name>`), then write `manifest.json`
/// LAST (`manifest.json.tmp` -> `manifest.json`).
pub fn offer_into(inbox: &Path, manifest: &mut GenManifest, artifact: &Path) -> Result<(), String> {
    std::fs::create_dir_all(inbox).map_err(|e| format!("mkdir {}: {e}", inbox.display()))?;
    let sha256 = sha256_file(artifact)?;
    let extension = artifact
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    if manifest.artifact.is_empty() {
        let short = &sha256[..12.min(sha256.len())];
        manifest.artifact = format!("{}-{short}.{extension}", manifest.app);
    }
    if !valid_artifact_name(&manifest.artifact) {
        return Err(format!("bad artifact name `{}`", manifest.artifact));
    }
    manifest.sha256 = sha256;
    manifest.size = std::fs::metadata(artifact)
        .map_err(|e| format!("stat {}: {e}", artifact.display()))?
        .len();

    let destination = inbox.join(&manifest.artifact);
    let current_ok = destination.is_file()
        && sha256_file(&destination)
            .map(|existing| existing == manifest.sha256)
            .unwrap_or(false);
    if !current_ok {
        let tmp = inbox.join(format!("{}.tmp", manifest.artifact));
        std::fs::copy(artifact, &tmp)
            .map_err(|e| format!("copy artifact to {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &destination)
            .map_err(|e| format!("rename artifact {}: {e}", destination.display()))?;
    }

    let json = serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?;
    let manifest_tmp = inbox.join("manifest.json.tmp");
    std::fs::write(&manifest_tmp, json).map_err(|e| format!("write manifest: {e}"))?;
    std::fs::rename(&manifest_tmp, inbox.join("manifest.json"))
        .map_err(|e| format!("rename manifest: {e}"))?;
    Ok(())
}

/// `offer_into(inbox_dir(app), manifest, artifact)`
pub fn offer(app: &str, manifest: &mut GenManifest, artifact: &Path) -> Result<(), String> {
    offer_into(&inbox_dir(app), manifest, artifact)
}

/// Create `inbox/rollback.req` so the app's Receiver rolls back on its next poll.
pub fn request_rollback(app: &str) -> Result<(), String> {
    let inbox = inbox_dir(app);
    std::fs::create_dir_all(&inbox).map_err(|e| format!("mkdir {}: {e}", inbox.display()))?;
    std::fs::write(inbox.join("rollback.req"), b"").map_err(|e| format!("write rollback.req: {e}"))
}
