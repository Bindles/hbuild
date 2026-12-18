//! Tiny git command helpers for the L1 lane. Never resolves conflicts.

use std::path::Path;
use std::process::{Command, Stdio};

/// Run git in `dir`; Ok(stdout) on exit 0, Err(stderr) otherwise.
pub fn run(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("run git: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let detail = if stderr.is_empty() { stdout } else { stderr };
        return Err(format!("git {}: {detail}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Run git in `dir`; Ok(true) when its exit status is 0. Spawn failure = Err.
pub fn ok(dir: &Path, args: &[&str]) -> Result<bool, String> {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("run git: {e}"))?;
    Ok(status.success())
}
