//! .ctnr file format — Cryptainer's portable container export format.
//!
//! File layout (binary):
//!   [0..4]   Magic bytes: "CNTR" (ASCII)
//!   [4]      Null byte: 0x00
//!   [5]      Version: u8 (current: 0x01)
//!   [6..10]  Header length: u32 little-endian
//!   [10..10+header_len]  JSON header (plaintext): ContainerHeader
//!   [10+header_len..]   Encrypted blob (AES-256-GCM output from crypto::encrypt)
//!
//! The header is plaintext so the app can display container metadata
//! (name, algorithm, hint) and verify integrity before asking for the password.

use crate::error::{CryptoError, Result};
use crate::vault::ContainerMeta;
use serde::{Deserialize, Serialize};

pub const MAGIC: &[u8; 4] = b"CNTR";
pub const NULL: u8 = 0x00;
pub const VERSION: u8 = 0x01;

/// Plaintext header stored at the start of every .ctnr file.
#[derive(Debug, Serialize, Deserialize)]
pub struct ContainerHeader {
    pub id: String,
    pub name: String,
    pub algo: String,
    pub kdf: String,
    pub kdf_params: serde_json::Value,
    pub hint: Option<String>,
    pub tags: Option<String>,
    pub file_count: u32,
    pub total_size: u64,
    pub created_at: String,
    pub modified_at: String,
    pub blob_sha256: String,
    #[serde(default = "default_format_version")]
    pub format_version: u8,
}

fn default_format_version() -> u8 { 1 }

/// Serialize a container into .ctnr binary format.
pub fn serialize(meta: &ContainerMeta, blob: &[u8]) -> Result<Vec<u8>> {
    let header = ContainerHeader {
        id: meta.id.clone(),
        name: meta.name.clone(),
        algo: meta.algo.clone(),
        kdf: meta.kdf_params.kdf.clone(),
        kdf_params: serde_json::to_value(&meta.kdf_params)?,
        hint: meta.hint.clone(),
        tags: meta.tags.clone(),
        file_count: meta.file_count,
        total_size: meta.total_size,
        created_at: meta.created_at.clone(),
        modified_at: meta.modified_at.clone(),
        blob_sha256: meta.blob_sha256.clone(),
        format_version: meta.format_version,
    };

    let header_json = serde_json::to_vec(&header)?;
    let header_len = u32::try_from(header_json.len())
        .map_err(|_| CryptoError::InvalidFormat("Header too large".into()))?;

    let mut out = Vec::with_capacity(10 + header_json.len() + blob.len());
    out.extend_from_slice(MAGIC);
    out.push(NULL);
    out.push(VERSION);
    out.extend_from_slice(&header_len.to_le_bytes());
    out.extend_from_slice(&header_json);
    out.extend_from_slice(blob);

    Ok(out)
}

/// Parse a .ctnr binary file into its header and blob.
pub fn deserialize(data: &[u8]) -> Result<(ContainerHeader, Vec<u8>)> {
    // Validate magic bytes
    if data.len() < 10 {
        return Err(CryptoError::InvalidFormat("File too short".into()));
    }
    if &data[0..4] != MAGIC {
        return Err(CryptoError::InvalidFormat("Not a .ctnr file".into()));
    }
    if data[4] != NULL {
        return Err(CryptoError::InvalidFormat("Invalid null byte".into()));
    }
    if data[5] != VERSION {
        return Err(CryptoError::InvalidFormat(format!(
            "Unsupported version: {}. Expected {}",
            data[5], VERSION
        )));
    }

    let header_len = u32::from_le_bytes(
        data[6..10].try_into().expect("data[6..10] is always 4 bytes after len check")
    ) as usize;
    if data.len() < 10 + header_len {
        return Err(CryptoError::InvalidFormat("Truncated header".into()));
    }

    let header: ContainerHeader = serde_json::from_slice(&data[10..10 + header_len])?;
    let blob = data[10 + header_len..].to_vec();

    Ok((header, blob))

}

/// The ID of an imported container ends up in a file path, so accept only a UUID.
pub fn container_id(id: &str) -> Result<String> {
    uuid::Uuid::parse_str(id)
        .map(|id| id.to_string())
        .map_err(|_| CryptoError::InvalidFormat("This file has an invalid container ID".into()))
}

/// Turn a file name from inside a container into one safe path component.
pub fn safe_file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .map(|c| if c.is_control() || r#":*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    match clean.trim_end_matches(['.', ' ']) {
        "" => "file".into(),
        name => name.into(),
    }
}

/// Write a file that must not exist yet.
pub fn write_new(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(data).inspect_err(|_| {
        if let Err(e) = std::fs::remove_file(path) {
            eprintln!("could not remove an unfinished file: {e}");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_ids_must_be_uuids() {
        for bad in ["", "..", "../../x", "/tmp/x", "test-id", "a\\b", "33333333-3333-4333-8333-333333333333/../x"] {
            assert!(container_id(bad).is_err(), "accepted {bad:?}");
        }
        let good = "33333333-3333-4333-8333-3333333333ab";
        assert_eq!(container_id(&good.to_uppercase()).unwrap(), good);
    }

    #[test]
    fn saved_copies_stay_in_the_chosen_folder() {
        for (name, safe) in [
            ("photo.jpg", "photo.jpg"),
            (".env", ".env"),
            ("../../.bashrc", ".bashrc"),
            ("/etc/passwd", "passwd"),
            ("..\\..\\run.bat", "run.bat"),
            ("C:evil", "C_evil"),
            ("a\nb", "a_b"),
            ("..", "file"),
            ("x/", "file"),
            ("", "file"),
        ] {
            assert_eq!(safe_file_name(name), safe);
        }
    }

    #[test]
    fn a_new_file_never_replaces_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        std::fs::write(&path, b"old").unwrap();
        assert!(write_new(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
    }
    use crate::crypto::KdfParams;

    fn dummy_meta() -> ContainerMeta {
        ContainerMeta {
            id: "test-id".into(),
            name: "Test".into(),
            algo: "AES-GCM-256".into(),
            kdf_params: KdfParams::argon2id_standard(),
            hint: Some("test hint".into()),
            tags: None,
            file_count: 2,
            total_size: 1024,
            blob_path: "/tmp/test.enc".into(),
            blob_sha256: "abc123".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            modified_at: "2026-01-01T00:00:00Z".into(),
            format_version: 1,
        }
    }

    #[test]
    fn serialize_deserialize_roundtrip() {
        let meta = dummy_meta();
        let blob = vec![1u8, 2, 3, 4, 5];
        let bytes = serialize(&meta, &blob).unwrap();
        let (header, recovered_blob) = deserialize(&bytes).unwrap();
        assert_eq!(header.id, meta.id);
        assert_eq!(recovered_blob, blob);
    }

    #[test]
    fn invalid_magic_rejected() {
        let mut bad = vec![0u8; 20];
        bad[0] = b'X';
        assert!(deserialize(&bad).is_err());
    }
}
