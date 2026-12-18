//! hbuild-core: manifest, inbox, verify, status and generation receiver for hbuild.
//!
//! Contract: SPEC.md section 6.4.

pub mod inbox;
pub mod manifest;
pub mod receiver;
pub mod status;
pub mod verify;

pub use manifest::{load_app_config, AppConfig, GenManifest};
pub use receiver::{Event, Receiver};
pub use status::{now_iso, Status};
