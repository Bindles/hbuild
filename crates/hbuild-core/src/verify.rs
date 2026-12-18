//! Artifact verification. SPEC 6.4.

use crate::manifest::{host_abi, host_target, host_wire, GenManifest};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

/// Lowercase hex sha256 of a file's bytes.
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Lowercase hex sha256 of a byte slice.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// True when `name` is a plain file name (no separators, no `..`, not empty).
pub fn valid_artifact_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains('\0')
}

/// Check a manifest against this host and the artifact file. Err = reason string.
/// Checks: hbuild version, app name, artifact name shape, target, abi, wire, size, sha256.
pub fn verify(manifest: &GenManifest, artifact: &Path, app: &str) -> Result<(), String> {
    if manifest.hbuild != 1 {
        return Err(format!("unsupported hbuild version {}", manifest.hbuild));
    }
    if manifest.app != app {
        return Err(format!(
            "app mismatch: manifest `{}`, host `{app}`",
            manifest.app
        ));
    }
    if !valid_artifact_name(&manifest.artifact) {
        return Err(format!("bad artifact name `{}`", manifest.artifact));
    }
    if artifact.file_name().and_then(|n| n.to_str()) != Some(manifest.artifact.as_str()) {
        return Err(format!("artifact path is not inbox/{}", manifest.artifact));
    }
    if manifest.target != host_target() {
        return Err(format!(
            "target mismatch: built for {}, this host is {}",
            manifest.target,
            host_target()
        ));
    }
    if manifest.abi != host_abi() {
        return Err(format!(
            "abi mismatch: {}, this host is {}",
            manifest.abi,
            host_abi()
        ));
    }
    if manifest.wire != host_wire() {
        return Err(format!(
            "wire mismatch: manifest {}, host {}",
            manifest.wire,
            host_wire()
        ));
    }
    let meta = std::fs::metadata(artifact)
        .map_err(|e| format!("missing artifact {}: {e}", artifact.display()))?;
    if meta.len() != manifest.size {
        return Err(format!(
            "size mismatch: file {} bytes, manifest {} bytes",
            meta.len(),
            manifest.size
        ));
    }
    let got = sha256_file(artifact)?;
    if got != manifest.sha256 {
        return Err(format!(
            "sha256 mismatch: file {got}, manifest {}",
            manifest.sha256
        ));
    }
    Ok(())
}
