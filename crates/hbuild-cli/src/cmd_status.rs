//! `hbuild status` / `hbuild rollback`. Contract: SPEC 6.6.

use hbuild_core::inbox::request_rollback;
use hbuild_core::manifest::{find_app_dir, load_app_config};
use hbuild_core::status::{status_path, Status};
use std::path::PathBuf;

fn app_name(app: Option<&str>) -> Result<String, String> {
    let start = match app {
        Some(path) => PathBuf::from(path),
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    let app_dir = find_app_dir(&start)?;
    let cfg = load_app_config(&app_dir)?;
    Ok(cfg.name)
}

fn short(sha: &Option<String>) -> String {
    match sha {
        Some(sha) if !sha.is_empty() => sha[..sha.len().min(12)].to_string(),
        _ => "-".to_string(),
    }
}

/// Human lines (generation, current/previous sha, target, state, error) or `--json` = status.json text.
pub fn status(app: Option<&str>, json: bool) -> Result<String, String> {
    let name = app_name(app)?;
    let path = status_path(&name);
    let text = std::fs::read_to_string(&path).map_err(|_| {
        format!(
            "no status for `{name}` at {} (run the app or `hbuild watch` first)",
            path.display()
        )
    })?;
    if json {
        return Ok(text);
    }
    let status: Status =
        serde_json::from_str(&text).map_err(|e| format!("bad status.json: {e}"))?;
    let mut lines = vec![
        format!("{:<10} {}", "app", status.app),
        format!("{:<10} {}", "state", status.state),
        format!("{:<10} {}", "generation", status.generation),
        format!("{:<10} {}", "current", short(&status.current)),
        format!("{:<10} {}", "previous", short(&status.previous)),
        format!("{:<10} {}", "target", status.target),
    ];
    if let Some(ms) = status.last_swap_ms {
        lines.push(format!("{:<10} {ms} ms", "last swap"));
    }
    if let Some(error) = &status.error {
        lines.push(format!("{:<10} {error}", "error"));
    }
    lines.push(format!("{:<10} {}", "pid", status.pid));
    lines.push(format!("{:<10} {}", "updated", status.updated_at));
    Ok(lines.join("\n"))
}

/// Write `inbox/rollback.req` for `app` (the app's Receiver performs it on its next poll).
pub fn rollback(app: Option<&str>) -> Result<(), String> {
    let name = app_name(app)?;
    request_rollback(&name)?;
    println!("rollback requested for `{name}` (the app swaps on its next poll)");
    Ok(())
}
