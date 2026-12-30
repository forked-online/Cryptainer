//! AES-256-GCM and Argon2id. Every key and plaintext buffer is wiped on drop.

use crate::error::{Error, Result};
use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce, Tag};
use argon2::{Algorithm, Argon2, Block, Params, Version};
use ctr::cipher::{BlockEncrypt, KeyIvInit, StreamCipher, StreamCipherSeek};
use ghash::{universal_hash::UniversalHash, GHash};
use rand::{rngs::OsRng, RngCore};
use std::sync::Mutex;
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

pub const SALT: usize = 16;
pub const NONCE: usize = 12;
pub const TAG: usize = 16;

pub type Key = Zeroizing<[u8; 32]>;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KdfParams {
    pub kdf: String,
    pub memory_kb: Option<u32>,
    pub iterations: u32,
    pub parallelism: Option<u32>,
}

impl KdfParams {
    /// Parameters can come from someone else's file, so bound the work they ask for.
    /// The strongest built-in level needs 256 MiB and half of the total allowed here.
    fn checked(&self) -> Result<Params> {
        let (m, t, p) = (
            self.memory_kb.unwrap_or(65536),
            self.iterations,
            self.parallelism.unwrap_or(1),
        );
        let ok = self.kdf == "argon2id"
            && (1..=4).contains(&p)
            && (1..=10).contains(&t)
            && (8 * p..=262_144).contains(&m)
            && u64::from(m) * u64::from(t) <= 1 << 21;
        if !ok {
            return Err(Error::invalid(
                "This container uses protection settings Cryptainer doesn't support.",
            ));
        }
        Params::new(m, t, p, Some(32)).map_err(|e| Error::invalid(e.to_string()))
    }

    pub fn validate(&self) -> Result<()> {
        self.checked().map(drop)
    }

    /// Relative cost, for estimating time from one measurement.
    pub fn cost(&self) -> f64 {
        f64::from(self.memory_kb.unwrap_or(65536)) * f64::from(self.iterations)
    }
}

pub fn derive_key(password: &str, salt: &[u8; SALT], params: &KdfParams) -> Result<Key> {
    // One at a time: two at the strongest level would need 512 MiB.
    static ONE: Mutex<()> = Mutex::new(());
    let params = params.checked()?;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut memory: Vec<Block> = Vec::new();
    memory
        .try_reserve_exact(params.block_count())
        .map_err(|_| Error::invalid("There isn't enough free memory for this protection level."))?;
    memory.resize(params.block_count(), Block::default());
    let mut key = Key::default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into_with_memory(password.as_bytes(), salt, key.as_mut(), &mut memory)
        .map_err(|e| Error::invalid(e.to_string()))?;
    Ok(key)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    OsRng.fill_bytes(&mut out);
    out
}

/// One container key, ready to use from several threads.
pub struct Cipher {
    key: Key,
    gcm: Aes256Gcm,
    aes: aes::Aes256,
    ghash_key: Zeroizing<[u8; 16]>,
}

impl Cipher {
    pub fn new(key: Key) -> Self {
        let aes = aes::Aes256::new(key.as_slice().into());
        let mut h = Zeroizing::new([0u8; 16]);
        aes.encrypt_block(h.as_mut_slice().into());
        Self {
            gcm: Aes256Gcm::new(key.as_slice().into()),
            aes,
            ghash_key: h,
            key,
        }
    }

    pub fn same_key(&self, other: &Key) -> bool {
        self.key.as_slice().ct_eq(other.as_slice()).into()
    }

    /// Encrypt in place under a fresh random nonce and append the tag.
    pub fn seal(&self, data: &mut Vec<u8>) -> Result<[u8; NONCE]> {
        let nonce = random();
        let tag = self
            .gcm
            .encrypt_in_place_detached(Nonce::from_slice(&nonce), b"", data)
            .map_err(|_| Error::invalid("Encryption failed."))?;
        data.extend_from_slice(&tag);
        Ok(nonce)
    }

    /// Authenticate and decrypt in place, removing the tag.
    pub fn open(&self, data: &mut Vec<u8>, nonce: &[u8; NONCE]) -> Result<()> {
        let len = data.len().checked_sub(TAG).ok_or(Error::Damaged)?;
        let tag = *Tag::from_slice(&data[len..]);
        data.truncate(len);
        self.gcm
            .decrypt_in_place_detached(Nonce::from_slice(nonce), b"", data, &tag)
            .map_err(|_| Error::Damaged)
    }

    /// Start checking a tag over ciphertext that arrives in pieces.
    pub fn verifier(&self, nonce: &[u8; NONCE]) -> Verifier {
        let mut mask = [0u8; 16];
        mask[..NONCE].copy_from_slice(nonce);
        mask[15] = 1;
        self.aes.encrypt_block((&mut mask).into());
        Verifier {
            hash: GHash::new(self.ghash_key.as_slice().into()),
            mask,
            len: 0,
        }
    }

    /// Check one complete sealed section without decrypting or changing it.
    pub fn verify(&self, sealed: &[u8], nonce: &[u8; NONCE]) -> Result<()> {
        let len = sealed.len().checked_sub(TAG).ok_or(Error::Damaged)?;
        let mut v = self.verifier(nonce);
        v.update(&sealed[..len]);
        v.finish(&sealed[len..])
    }

    /// Decrypt part of one long section. The caller must have verified all of it.
    /// Needed because old versions sealed each file, however large, as one section.
    pub fn decrypt_verified_at(&self, nonce: &[u8; NONCE], position: u64, data: &mut [u8]) -> Result<()> {
        let mut iv = [0u8; 16];
        iv[..NONCE].copy_from_slice(nonce);
        iv[15] = 2; // GCM uses counter 1 for the tag and starts data at 2
        let mut ctr = ctr::Ctr32BE::<aes::Aes256>::new(self.key.as_slice().into(), &iv.into());
        ctr.try_seek(position).map_err(|_| Error::Damaged)?;
        ctr.try_apply_keystream(data).map_err(|_| Error::Damaged)
    }
}

pub struct Verifier {
    hash: GHash,
    mask: [u8; 16],
    len: u64,
}

impl Verifier {
    /// Every call except the last must pass a multiple of 16 bytes.
    pub fn update(&mut self, ciphertext: &[u8]) {
        debug_assert!(self.len.is_multiple_of(16));
        self.hash.update_padded(ciphertext);
        self.len += ciphertext.len() as u64;
    }

    pub fn finish(mut self, tag: &[u8]) -> Result<()> {
        let mut lengths = [0u8; 16];
        lengths[8..].copy_from_slice(&(self.len * 8).to_be_bytes());
        self.hash.update(&[lengths.into()]);
        let mut expected: [u8; 16] = self.hash.finalize().into();
        expected.iter_mut().zip(self.mask).for_each(|(a, b)| *a ^= b);
        if bool::from(expected.ct_eq(tag)) {
            Ok(())
        } else {
            Err(Error::Damaged)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cipher() -> Cipher {
        Cipher::new(Zeroizing::new([42; 32]))
    }

    #[test]
    fn our_piecewise_gcm_agrees_with_the_library() {
        let c = cipher();
        for len in [0usize, 1, 15, 16, 17, 31, 32, 4096, 100_003] {
            let plain: Vec<u8> = (0..len).map(|i| (i * 7) as u8).collect();
            let mut sealed = plain.clone();
            let nonce = c.seal(&mut sealed).unwrap();
            c.verify(&sealed, &nonce).unwrap();
            let mut v = c.verifier(&nonce);
            sealed[..len].chunks(48).for_each(|p| v.update(p));
            v.finish(&sealed[len..]).unwrap();
            for at in [0, len / 3, len.saturating_sub(5)] {
                let mut part = sealed[at..len].to_vec();
                c.decrypt_verified_at(&nonce, at as u64, &mut part).unwrap();
                assert_eq!(part, plain[at..]);
            }
            for i in [0, sealed.len() / 2, sealed.len() - 1] {
                sealed[i] ^= 1;
                assert!(c.verify(&sealed, &nonce).is_err());
                sealed[i] ^= 1;
            }
            c.open(&mut sealed, &nonce).unwrap();
            assert_eq!(sealed, plain);
        }
    }

    #[test]
    fn protection_settings_are_bounded() {
        let p = |m, t, l| KdfParams {
            kdf: "argon2id".into(),
            memory_kb: Some(m),
            iterations: t,
            parallelism: Some(l),
        };
        for ok in [p(16384, 1, 1), p(65536, 2, 1), p(131072, 3, 1), p(262144, 4, 2)] {
            ok.validate().unwrap();
        }
        for bad in [
            p(4_000_000, 1, 1),
            p(262144, 10, 1),
            p(65536, 0, 1),
            p(65536, 1, 64),
            p(7, 1, 1),
            p(u32::MAX, u32::MAX, u32::MAX.wrapping_add(2)),
        ] {
            assert!(bad.validate().is_err());
        }
        assert!(KdfParams {
            kdf: "pbkdf2".into(),
            ..p(65536, 2, 1)
        }
        .validate()
        .is_err());
    }
}
