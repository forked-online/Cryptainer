//! Cryptainer's engine: encryption, the container format, storage and jobs.
//! It knows nothing about Tauri, windows or Android, so all of it is testable
//! and usable from other programs.
//!
//! ```
//! use cryptainer_core::{CreateRequest, Ctl, KdfParams, Source, Vault};
//! use std::sync::Arc;
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() -> cryptainer_core::Result<()> {
//! # let dir = tempfile::tempdir().unwrap();
//! let vault = Vault::open(dir.path()).await?;
//! let password = || "correct horse battery staple".to_owned().into();
//! let text = b"only for me".to_vec();
//!
//! let container = vault
//!     .create(
//!         CreateRequest {
//!             name: "Notes".into(),
//!             password: password(),
//!             // The app's Standard protection level.
//!             kdf: KdfParams { kdf: "argon2id".into(), memory_kb: Some(65536), iterations: 2, parallelism: Some(1) },
//!             hint: None,
//!             tags: None,
//!             files: vec![Source {
//!                 name: "note.txt".into(),
//!                 mime: "text/plain".into(),
//!                 size: Some(text.len() as u64),
//!                 data: Box::new(std::io::Cursor::new(text)), // any reader
//!             }],
//!         },
//!         Arc::new(Ctl::default()), // progress, and a way to stop
//!     )
//!     .await?;
//!
//! let open = vault.unlock(&container.id, password(), Arc::default()).await?;
//! let part = vault.read(&container.id, &open.files[0].id, 5, 100).await?;
//! assert_eq!(&part[..], b"for me");
//! vault.lock(&container.id).await;
//! # Ok(())
//! # }
//! ```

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
