//! Live status (`status.json`). SPEC 6.3.

use crate::inbox::app_state_dir;
use crate::manifest::host_target;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub schema: u32,
    pub app: String,
    /// `serving` | `no_generation` | `error`
    pub state: String,
    pub generation: u64,
    pub current: Option<String>,
    pub previous: Option<String>,
    pub target: String,
    pub error: Option<String>,
    pub last_swap_ms: Option<u64>,
    pub pid: u32,
    pub updated_at: String,
}

/// Current UTC time as RFC 3339 seconds, e.g. `2026-12-17T22:00:00Z`.
pub fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Status {
    /// A fresh `no_generation` status for `app` on this host.
    pub fn initial(app: &str) -> Status {
        Status {
            schema: 1,
            app: app.to_string(),
            state: "no_generation".to_string(),
            generation: 0,
            current: None,
            previous: None,
            target: host_target(),
            error: None,
            last_swap_ms: None,
            pid: std::process::id(),
            updated_at: now_iso(),
        }
    }
}

pub fn status_path(app: &str) -> std::path::PathBuf {
    app_state_dir(app).join("status.json")
}

pub fn read_status(app: &str) -> Option<Status> {
    let text = std::fs::read_to_string(status_path(app)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_status(app: &str, status: &Status) -> Result<(), String> {
    let dir = app_state_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(status).map_err(|e| e.to_string())?;
    let tmp = dir.join("status.json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("write status: {e}"))?;
    std::fs::rename(&tmp, dir.join("status.json")).map_err(|e| format!("rename status: {e}"))?;
    Ok(())
}
