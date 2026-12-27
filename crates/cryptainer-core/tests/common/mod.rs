#![allow(dead_code)]
use cryptainer_core::*;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub const PW: &str = "correct-horse-battery-staple";

pub fn pw(s: &str) -> zeroize::Zeroizing<String> {
    s.to_owned().into()
}

pub fn kdf() -> KdfParams {
    KdfParams {
        kdf: "argon2id".into(),
        memory_kb: Some(8192),
        iterations: 1,
        parallelism: Some(1),
    }
}

pub fn ctl() -> Arc<Ctl> {
    Arc::default()
}

/// Different at every position and for every file, so swapped data can't pass.
pub fn pattern(seed: u64, at: u64, buf: &mut [u8]) {
    for (i, b) in buf.iter_mut().enumerate() {
        let x = at + i as u64;
        *b = (x.wrapping_mul(31) ^ (x >> 8).wrapping_mul(seed + 7) ^ (x >> 21).wrapping_mul(13)) as u8;
    }
}

pub fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut v = vec![0; len];
    pattern(seed, 0, &mut v);
    v
}

pub struct Pattern {
    pub seed: u64,
    pub at: u64,
    pub len: u64,
}

impl Read for Pattern {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (self.len - self.at).min(buf.len() as u64) as usize;
        pattern(self.seed, self.at, &mut buf[..n]);
        self.at += n as u64;
        Ok(n)
    }
}

pub fn source(name: &str, seed: u64, len: u64) -> Source {
    Source {
        name: name.into(),
        mime: "video/mp4".into(),
        size: Some(len),
        data: Box::new(Pattern { seed, at: 0, len }),
    }
}

pub fn request(name: &str, files: Vec<Source>) -> CreateRequest {
    CreateRequest {
        name: name.into(),
        password: pw(PW),
        kdf: kdf(),
        hint: None,
        tags: None,
        files,
    }
}

pub fn blobs(dir: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir.join("blobs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}
