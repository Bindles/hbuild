//! Transport trait + v1.0 DirTransport. Contract: SPEC 6.7.

use hbuild_core::manifest::GenManifest;
use std::path::Path;

pub trait Transport {
    /// Offer `manifest` + `artifact` into `inbox` (the receiver's inbox dir).
    fn send(&self, inbox: &Path, manifest: &mut GenManifest, artifact: &Path)
        -> Result<(), String>;
}

/// Copies the artifact and writes the manifest atomically into a directory (shared folder,
/// mounted drive, or a local inbox for tests). Delegates the atomic offer to
/// `hbuild_core::inbox::offer_into`.
pub struct DirTransport;

impl Transport for DirTransport {
    fn send(
        &self,
        inbox: &Path,
        manifest: &mut GenManifest,
        artifact: &Path,
    ) -> Result<(), String> {
        if !artifact.is_file() {
            return Err(format!("artifact not found: {}", artifact.display()));
        }
        hbuild_core::inbox::offer_into(inbox, manifest, artifact)
    }
}
