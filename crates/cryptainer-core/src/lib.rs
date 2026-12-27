//! Cryptainer's engine: encryption, the container format, storage and jobs.
//! It knows nothing about Tauri, windows or Android, so all of it is testable.

pub mod crypto;
pub mod ctl;
pub mod error;
pub mod format;
pub mod names;
mod store;
pub mod vault;

pub use crypto::KdfParams;
pub use ctl::{Ctl, Stage};
pub use error::{Error, Result};
pub use format::Source;
pub use store::{AuditEvent, ContainerMeta, Interrupted};
pub use vault::{CopyResult, CreateRequest, FileEntry, Saved, Vault};
