//! The encrypted file on disk.
//!
//! Format 2: `salt 16 | metadata length u32 LE | nonce 12 | sealed metadata | file sections`.
//! A file section is a run of chunks, each sealed on its own, so any part of a
//! file can be read without touching the rest. Version 1.0.0 sealed each whole
//! file as one section; those are still read, and rewritten in chunks on edit.
//! Format 1: `salt 16 | nonce 12 | sealed JSON holding every file`.

use crate::crypto::{derive_key, Cipher, KdfParams, Verifier, NONCE, SALT, TAG};
use crate::ctl::{Ctl, Stage};
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex, OnceLock};
use zeroize::{Zeroize, Zeroizing};

pub const CHUNK: usize = 2 * 1024 * 1024;
const HEADER: u64 = (SALT + 4 + NONCE) as u64;
const MAX_META: u64 = 50 * 1024 * 1024;
/// Larger than any version has written; bounds the memory one read can need.
const MAX_CHUNK: u64 = 16 * 1024 * 1024;
/// Space reserved when a source can't say how big it is.
const UNKNOWN_SIZE: u64 = 16 << 30;
const CACHED_CHUNKS: usize = 4;

type Plain = Zeroizing<Vec<u8>>;
type EachPart<'a> = &'a mut dyn FnMut(&[u8]) -> Result<()>;
type EachChunk<'a> = &'a mut dyn FnMut(&[u8], [u8; NONCE]) -> Result<()>;

#[derive(Serialize, Deserialize)]
struct Metadata {
    version: u8,
    files: Vec<FileMeta>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FileMeta {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// Written for old readers, never trusted: some versions stored it wrong.
    offset: u64,
    data_nonce: [u8; NONCE],
    sha256: String,
    chunks: Option<Vec<ChunkMeta>>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct ChunkMeta {
    offset: u64,
    nonce: [u8; NONCE],
    size: u64,
}

/// Something to add to a container.
pub struct Source {
    pub name: String,
    pub mime: String,
    /// Exact size if known. Android can't always tell.
    pub size: Option<u64>,
    pub data: Box<dyn Read + Send>,
}

pub(crate) enum Item<'a> {
    New { id: String, source: Source },
    Keep { from: &'a Blob, index: usize },
}

/// One sealed run of bytes.
struct Section {
    at: u64,       // position in the blob
    plain_at: u64, // position in the file it belongs to
    size: u64,     // plaintext bytes
    nonce: [u8; NONCE],
}

struct Entry {
    meta: FileMeta,
    sections: Vec<Section>,
    /// Old single-section files: whether the whole section authenticated.
    verified: OnceLock<bool>,
}

/// An open container. Holds the file open, so reads keep working and stay
/// consistent even while an edit replaces it.
pub(crate) struct Blob {
    file: File,
    pub cipher: Arc<Cipher>,
    pub salt: [u8; SALT],
    entries: Vec<Entry>,
    /// SHA-256 of everything before the file sections, as it was when it opened.
    head: [u8; 32],
    /// False if the file is shorter or longer than its contents say.
    pub complete: bool,
    cache: Mutex<VecDeque<(usize, usize, Arc<Plain>)>>,
}

fn read_at(file: &File, mut buf: &mut [u8], mut at: u64) -> Result<()> {
    while !buf.is_empty() {
        #[cfg(unix)]
        let read = std::os::unix::fs::FileExt::read_at(file, buf, at);
        #[cfg(windows)]
        let read = std::os::windows::fs::FileExt::seek_read(file, buf, at);
        match read {
            Ok(0) => return Err(Error::Damaged),
            Ok(n) => {
                buf = &mut buf[n..];
                at += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn to_usize(n: u64) -> Result<usize> {
    usize::try_from(n).map_err(|_| Error::Damaged)
}

fn sum(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(Error::Damaged)
}

pub(crate) enum Opened {
    V2(Blob),
    /// Format 1, authenticated and unpacked, ready to be rewritten.
    V1(Vec<(String, Source)>, Arc<Cipher>, [u8; SALT]),
}

/// Open with a password. The label can be wrong after an interrupted old
/// migration, so the data decides; it only says whether format 1 is possible.
pub(crate) fn open(file: File, password: &str, params: &KdfParams, label: u8) -> Result<Opened> {
    let mut salt = [0; SALT];
    read_at(&file, &mut salt, 0)?;
    let cipher = Arc::new(Cipher::new(derive_key(password, &salt, params)?));
    let copy = file.try_clone()?;
    let error = match Blob::open(file, cipher.clone()) {
        Ok(blob) => return Ok(Opened::V2(blob)),
        Err(e @ (Error::WrongPassword | Error::Damaged)) => e,
        Err(e) => return Err(e),
    };
    if label != 1 {
        return Err(error);
    }
    let files = read_v1(&copy, &cipher)?;
    Ok(Opened::V1(files, cipher, salt))
}

fn read_v1(file: &File, cipher: &Cipher) -> Result<Vec<(String, Source)>> {
    #[derive(Deserialize)]
    struct Payload {
        files: Vec<V1File>,
    }
    #[derive(Deserialize)]
    struct V1File {
        id: String,
        name: String,
        mime: String,
        data: Vec<u8>,
    }
    let start = (SALT + NONCE) as u64;
    let size = file
        .metadata()?
        .len()
        .checked_sub(start + TAG as u64)
        .ok_or(Error::Damaged)?;
    let mut nonce = [0; NONCE];
    read_at(file, &mut nonce, SALT as u64)?;
    let section = Section {
        at: start,
        plain_at: 0,
        size,
        nonce,
    };
    // Format 1 keeps nothing outside the sealed part, so a mismatch means the password.
    verify_long(file, cipher, &section, None).map_err(|e| match e {
        Error::Damaged => Error::WrongPassword,
        e => e,
    })?;
    // ponytail: holds the unpacked files in memory. Format 1 was written the same
    // way by pre-release versions, so these containers are small.
    let reader = std::io::BufReader::with_capacity(
        1 << 20,
        LongReader {
            file,
            cipher,
            section,
            at: 0,
        },
    );
    let payload: Payload = serde_json::from_reader(reader).map_err(|_| Error::Damaged)?;
    Ok(payload
        .files
        .into_iter()
        .map(|f| {
            let size = Some(f.data.len() as u64);
            let data = Box::new(WipedReader {
                data: Zeroizing::new(f.data),
                at: 0,
            });
            (
                f.id,
                Source {
                    name: f.name,
                    mime: f.mime,
                    size,
                    data,
                },
            )
        })
        .collect())
}

struct WipedReader {
    data: Plain,
    at: usize,
}

impl Read for WipedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (&self.data[self.at..]).read(buf)?;
        self.at += n;
        Ok(n)
    }
}

/// Reads a verified long section piece by piece.
struct LongReader<'a> {
    file: &'a File,
    cipher: &'a Cipher,
    section: Section,
    at: u64,
}

impl Read for LongReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (self.section.size - self.at).min(buf.len() as u64) as usize;
        let part = &mut buf[..n];
        read_at(self.file, part, self.section.at + self.at)
            .and_then(|()| self.cipher.decrypt_verified_at(&self.section.nonce, self.at, part))
            .map_err(std::io::Error::other)?;
        self.at += n as u64;
        Ok(n)
    }
}

/// Authenticate a section of any length with a small buffer.
fn verify_long(file: &File, cipher: &Cipher, s: &Section, mut each: Option<EachPart>) -> Result<()> {
    let mut buf = vec![0; CHUNK];
    let mut verifier = cipher.verifier(&s.nonce);
    let mut at = 0;
    while at < s.size {
        let n = to_usize((s.size - at).min(CHUNK as u64))?;
        read_at(file, &mut buf[..n], s.at + at)?;
        verifier.update(&buf[..n]);
        if let Some(f) = each.as_mut() {
            f(&buf[..n])?;
        }
        at += n as u64;
    }
    let mut tag = [0; TAG];
    read_at(file, &mut tag, s.at + s.size)?;
    if let Some(f) = each.as_mut() {
        f(&tag)?;
    }
    verifier.finish(&tag)
}

impl Blob {
    pub fn open(file: File, cipher: Arc<Cipher>) -> Result<Self> {
        let len = file.metadata()?.len();
        let mut head = [0; HEADER as usize];
        read_at(&file, &mut head, 0)?;
        let mut salt = [0; SALT];
        salt.copy_from_slice(&head[..SALT]);
        let mut meta_len = [0; 4];
        meta_len.copy_from_slice(&head[SALT..SALT + 4]);
        let meta_len = u64::from(u32::from_le_bytes(meta_len));
        let mut nonce = [0; NONCE];
        nonce.copy_from_slice(&head[SALT + 4..]);
        let data_start = HEADER + meta_len;
        if meta_len > MAX_META || data_start > len {
            return Err(Error::Damaged);
        }
        let mut json = Zeroizing::new(vec![0; to_usize(meta_len)?]);
        read_at(&file, &mut json, HEADER)?;
        let digest = Sha256::new().chain_update(head).chain_update(&*json).finalize().into();
        cipher.open(&mut json, &nonce).map_err(|_| Error::WrongPassword)?;
        let meta: Metadata = serde_json::from_slice(&json).map_err(|_| Error::Damaged)?;

        let mut at = data_start;
        let mut entries = Vec::with_capacity(meta.files.len());
        for meta in meta.files {
            let whole = [ChunkMeta {
                offset: 0,
                nonce: meta.data_nonce,
                size: meta.size,
            }];
            let chunks = meta.chunks.as_deref().unwrap_or(&whole);
            let mut plain_at = 0;
            let mut sections = Vec::with_capacity(chunks.len());
            for c in chunks {
                if meta.chunks.is_some() && c.size > MAX_CHUNK {
                    return Err(Error::Damaged);
                }
                sections.push(Section {
                    at,
                    plain_at,
                    size: c.size,
                    nonce: c.nonce,
                });
                plain_at = sum(plain_at, c.size)?;
                at = sum(at, sum(c.size, TAG as u64)?)?;
            }
            if plain_at != meta.size {
                return Err(Error::Damaged);
            }
            entries.push(Entry {
                meta,
                sections,
                verified: OnceLock::new(),
            });
        }
        Ok(Self {
            file,
            cipher,
            salt,
            entries,
            head: digest,
            complete: at == len,
            cache: Mutex::default(),
        })
    }

    pub fn files(&self) -> impl Iterator<Item = &FileMeta> {
        self.entries.iter().map(|e| &e.meta)
    }

    pub fn index(&self, id: &str) -> Result<usize> {
        self.entries.iter().position(|e| e.meta.id == id).ok_or(Error::NotFound)
    }

    pub fn meta(&self, index: usize) -> &FileMeta {
        &self.entries[index].meta
    }

    pub fn clear_cache(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn verify_whole(&self, e: &Entry) -> Result<()> {
        // Two first reads at once may both check; the result is the same.
        let ok = match e.verified.get() {
            Some(ok) => *ok,
            None => match verify_long(&self.file, &self.cipher, &e.sections[0], None) {
                Ok(()) => *e.verified.get_or_init(|| true),
                Err(Error::Damaged) => *e.verified.get_or_init(|| false),
                Err(other) => return Err(other),
            },
        };
        if ok {
            Ok(())
        } else {
            Err(Error::Damaged)
        }
    }

    /// Read part of a file, decrypting only the chunks that contain it.
    /// Returns fewer bytes only at the end of the file.
    pub fn read(&self, index: usize, at: u64, len: usize) -> Result<Plain> {
        let e = self.entries.get(index).ok_or(Error::NotFound)?;
        let end = at.saturating_add(len as u64).min(e.meta.size);
        if at >= end {
            return Ok(Plain::default());
        }
        let mut out = Zeroizing::new(Vec::with_capacity(to_usize(end - at)?));
        if e.meta.chunks.is_none() {
            self.verify_whole(e)?;
            let s = &e.sections[0];
            out.resize(to_usize(end - at)?, 0);
            read_at(&self.file, &mut out, s.at + at)?;
            self.cipher.decrypt_verified_at(&s.nonce, at, &mut out)?;
            return Ok(out);
        }
        let mut i = e.sections.partition_point(|s| s.plain_at + s.size <= at);
        let mut at = at;
        while at < end {
            let s = &e.sections[i];
            let chunk = self.chunk(index, i, s)?;
            let from = to_usize(at - s.plain_at)?;
            let to = to_usize((end - s.plain_at).min(s.size))?;
            out.extend_from_slice(&chunk[from..to]);
            at = s.plain_at + to as u64;
            i += 1;
        }
        Ok(out)
    }

    /// Players ask for many small ranges, so keep the last few chunks.
    fn chunk(&self, file: usize, index: usize, s: &Section) -> Result<Arc<Plain>> {
        let cached = |c: &VecDeque<(usize, usize, Arc<Plain>)>| {
            c.iter()
                .find(|(f, i, _)| (*f, *i) == (file, index))
                .map(|(_, _, d)| d.clone())
        };
        if let Some(hit) = cached(&self.cache.lock().unwrap_or_else(|e| e.into_inner())) {
            return Ok(hit);
        }
        let mut data = self.sealed(s)?;
        self.cipher.open(&mut data, &s.nonce)?;
        let data = Arc::new(Zeroizing::new(data));
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() == CACHED_CHUNKS {
            cache.pop_front();
        }
        cache.push_back((file, index, data.clone()));
        Ok(data)
    }

    fn sealed(&self, s: &Section) -> Result<Vec<u8>> {
        let mut data = vec![0; to_usize(s.size)? + TAG];
        read_at(&self.file, &mut data, s.at)?;
        Ok(data)
    }

    /// Copy a whole file out, without filling the preview cache.
    pub fn copy(&self, index: usize, out: &mut dyn Write, ctl: &Ctl) -> Result<()> {
        let e = &self.entries[index];
        if e.meta.chunks.is_none() {
            self.verify_whole(e)?;
            let mut reader = WholeReader::new(self, e);
            let mut buf = Zeroizing::new(vec![0; CHUNK]);
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    return Ok(());
                }
                out.write_all(&buf[..n])?;
                ctl.add(n as u64)?;
            }
        }
        for s in &e.sections {
            let mut data = Zeroizing::new(self.sealed(s)?);
            self.cipher.open(&mut data, &s.nonce)?;
            out.write_all(&data)?;
            ctl.add(s.size)?;
        }
        Ok(())
    }

    /// Bytes `check` will report as work.
    pub fn work(&self) -> u64 {
        self.files().map(|f| f.size).sum()
    }

    /// Read everything once, authenticating every section and hashing the file.
    /// Returns the SHA-256 and the files that are damaged.
    pub fn check(&self, ctl: &Ctl) -> Result<(String, Vec<usize>)> {
        let mut bad = Vec::new();
        let mut hash = Sha256::new();
        let start = self.entries.iter().flat_map(|e| &e.sections).map(|s| s.at).next();
        let len = self.file.metadata()?.len();
        let mut head = vec![0; to_usize(start.unwrap_or(len).min(len))?];
        read_at(&self.file, &mut head, 0)?;
        // The open copy of the list is fine, so without this the damage would go unseen until it locks.
        if Sha256::digest(&head)[..] != self.head {
            return Err(Error::invalid(
                "This container's file list is damaged on disk, so it won't open again once it locks. Save copies of your files now.",
            ));
        }
        hash.update(&head);
        let threads = threads();
        for (i, e) in self.entries.iter().enumerate() {
            ctl.file(i, &e.meta.name);
            let result = if e.meta.chunks.is_none() {
                verify_long(
                    &self.file,
                    &self.cipher,
                    &e.sections[0],
                    Some(&mut |part| {
                        hash.update(part);
                        ctl.add(part.len() as u64)
                    }),
                )
            } else {
                e.sections.chunks(threads).try_for_each(|batch| {
                    let data = batch.iter().map(|s| self.sealed(s)).collect::<Result<Vec<_>>>()?;
                    let ok = std::thread::scope(|scope| {
                        let checks: Vec<_> = batch
                            .iter()
                            .zip(&data)
                            .map(|(s, d)| scope.spawn(|| self.cipher.verify(d, &s.nonce).is_ok()))
                            .collect();
                        data.iter().for_each(|d| hash.update(d));
                        checks.into_iter().all(|c| c.join().unwrap_or(false))
                    });
                    ctl.add(batch.iter().map(|s| s.size).sum())?;
                    if ok {
                        Ok(())
                    } else {
                        Err(Error::Damaged)
                    }
                })
            };
            match result {
                Ok(()) => {}
                Err(Error::Damaged) => bad.push(i),
                Err(other) => return Err(other),
            }
        }
        if bad.is_empty() && !self.complete {
            return Err(Error::Damaged);
        }
        Ok((hex::encode(hash.finalize()), bad))
    }
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().min(4))
}

fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK as u64)
}

/// Longest metadata these items can need once their nonces and offsets are known.
fn reserve(items: &[Item]) -> Result<usize> {
    let widest = |id: &str, name: &str, mime: &str, sha256: &str| FileMeta {
        id: id.into(),
        name: name.into(),
        mime: mime.into(),
        size: u64::MAX,
        offset: u64::MAX,
        data_nonce: [255; NONCE],
        sha256: sha256.into(),
        chunks: Some(Vec::new()),
    };
    let chunk = json(&ChunkMeta {
        offset: u64::MAX,
        nonce: [255; NONCE],
        size: u64::MAX,
    })? + 1;
    let mut total = 64;
    for item in items {
        let (meta, chunks) = match item {
            Item::New { id, source: s } => (
                widest(id, &s.name, &s.mime, ""),
                chunk_count(s.size.unwrap_or(UNKNOWN_SIZE)),
            ),
            Item::Keep { from, index } => {
                let m = from.meta(*index);
                let n = m.chunks.as_ref().map_or(chunk_count(m.size), |c| c.len() as u64);
                (widest(&m.id, &m.name, &m.mime, &m.sha256), n)
            }
        };
        total += json(&meta)? + 1 + chunk * to_usize(chunks)?;
    }
    if total as u64 > MAX_META - TAG as u64 {
        return Err(Error::invalid(
            "That's too much for one container. Split it into smaller ones.",
        ));
    }
    Ok(total)
}

/// Length of a value as JSON.
fn json(value: &impl Serialize) -> Result<usize> {
    serde_json::to_vec(value)
        .map(|v| v.len())
        .map_err(|e| Error::invalid(e.to_string()))
}

/// Fill the buffer unless the source ends first.
fn fill(source: &mut dyn Read, buf: &mut Vec<u8>) -> Result<()> {
    buf.reserve_exact(CHUNK + TAG);
    source.take(CHUNK as u64).read_to_end(buf)?;
    Ok(())
}

/// Write a container front to back in one pass, with a few chunks in memory.
/// Space for the metadata is set aside first and filled in at the end, padded
/// with spaces, which JSON ignores.
pub(crate) fn write(out: &mut File, cipher: &Cipher, salt: &[u8; SALT], items: Vec<Item>, ctl: &Ctl) -> Result<()> {
    let reserved = reserve(&items)?;
    let sealed_len = (reserved + TAG) as u64;
    let data_start = HEADER + sealed_len;
    out.seek(SeekFrom::Start(data_start))?;
    let mut at = data_start;
    let mut files = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let offset = at;
        let mut chunks = Vec::new();
        let mut put = |out: &mut File, sealed: &[u8], nonce| -> Result<()> {
            out.write_all(sealed)?;
            let size = (sealed.len() - TAG) as u64;
            chunks.push(ChunkMeta {
                offset: at - offset,
                nonce,
                size,
            });
            at += sealed.len() as u64;
            ctl.add(size)
        };
        let mut meta = match item {
            Item::New { id, mut source } => {
                ctl.file(i, &source.name);
                let size = seal_all(&mut *source.data, source.size, cipher, &mut |s, n| put(out, s, n))?;
                FileMeta {
                    id,
                    name: source.name,
                    mime: source.mime,
                    size,
                    offset,
                    data_nonce: [0; NONCE],
                    sha256: String::new(),
                    chunks: None,
                }
            }
            Item::Keep { from, index } => {
                let e = &from.entries[index];
                ctl.file(i, &e.meta.name);
                if e.meta.chunks.is_some() {
                    for s in &e.sections {
                        let sealed = from.sealed(s)?;
                        cipher.verify(&sealed, &s.nonce)?;
                        put(out, &sealed, s.nonce)?;
                    }
                } else {
                    from.verify_whole(e)?;
                    let mut reader = WholeReader::new(from, e);
                    seal_all(&mut reader, Some(e.meta.size), cipher, &mut |s, n| put(out, s, n))?;
                }
                FileMeta {
                    offset,
                    data_nonce: [0; NONCE],
                    ..e.meta.clone()
                }
            }
        };
        meta.chunks = Some(chunks);
        files.push(meta);
    }
    let mut json = Zeroizing::new(Vec::with_capacity(reserved + TAG));
    serde_json::to_writer(&mut *json, &Metadata { version: 2, files }).map_err(|e| Error::invalid(e.to_string()))?;
    if json.len() > reserved {
        return Err(changed());
    }
    json.resize(reserved, b' ');
    let nonce = cipher.seal(&mut json)?;
    out.seek(SeekFrom::Start(0))?;
    out.write_all(salt)?;
    let len = u32::try_from(sealed_len).map_err(|_| Error::invalid("Too many files."))?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(&nonce)?;
    out.write_all(&json)?;
    Ok(())
}

fn changed() -> Error {
    Error::invalid("A file changed while it was being locked. Nothing was saved. Try again.")
}

/// Reads an old single-section file and authenticates the very bytes it hands out.
/// An earlier check isn't enough: the disk can go bad after it. The last piece is held
/// back until the tag matches, so the reader never ends normally on damaged data.
struct WholeReader<'a> {
    file: &'a File,
    cipher: &'a Cipher,
    section: &'a Section,
    verifier: Option<Verifier>,
    at: u64,
    piece: Plain,
    used: usize,
}

impl<'a> WholeReader<'a> {
    fn new(blob: &'a Blob, entry: &'a Entry) -> Self {
        let section = &entry.sections[0];
        Self {
            file: &blob.file,
            cipher: &blob.cipher,
            section,
            verifier: Some(blob.cipher.verifier(&section.nonce)),
            at: 0,
            piece: Plain::default(),
            used: 0,
        }
    }

    fn next(&mut self) -> Result<()> {
        let Some(verifier) = self.verifier.as_mut() else {
            return Ok(());
        };
        let s = self.section;
        let n = to_usize((s.size - self.at).min(CHUNK as u64))?;
        let mut piece = Zeroizing::new(vec![0; n]);
        read_at(self.file, &mut piece, s.at + self.at)?;
        verifier.update(&piece);
        self.cipher.decrypt_verified_at(&s.nonce, self.at, &mut piece)?;
        self.at += n as u64;
        if self.at == s.size {
            let mut tag = [0; TAG];
            read_at(self.file, &mut tag, s.at + s.size)?;
            if let Some(v) = self.verifier.take() {
                v.finish(&tag)?;
            }
        }
        (self.piece, self.used) = (piece, 0);
        Ok(())
    }
}

impl Read for WholeReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.used == self.piece.len() {
            self.piece.clear();
            self.used = 0;
            self.next().map_err(std::io::Error::other)?;
        }
        let n = (&self.piece[self.used..]).read(buf)?;
        self.used += n;
        Ok(n)
    }
}

/// Seal a stream on several threads, handing chunks over in order.
fn seal_all(source: &mut dyn Read, expected: Option<u64>, cipher: &Cipher, put: EachChunk) -> Result<u64> {
    let mut buffers: Vec<Vec<u8>> = (0..threads()).map(|_| Vec::new()).collect();
    let mut size = 0u64;
    let result = loop {
        let mut used = 0;
        let mut ended = false;
        for buf in &mut buffers {
            buf.clear();
            if let Err(e) = fill(source, buf) {
                buffers.iter_mut().for_each(Zeroize::zeroize);
                return Err(e);
            }
            size += buf.len() as u64;
            ended = buf.len() < CHUNK;
            used += usize::from(!buf.is_empty());
            if ended {
                break;
            }
        }
        if size > expected.unwrap_or(UNKNOWN_SIZE) {
            break Err(changed());
        }
        let sealed = std::thread::scope(|scope| {
            let work: Vec<_> = buffers[..used]
                .iter_mut()
                .map(|b| scope.spawn(|| cipher.seal(b)))
                .collect();
            work.into_iter()
                .map(|w| w.join().unwrap_or_else(|_| Err(Error::invalid("Encryption failed."))))
                .collect::<Result<Vec<_>>>()
        });
        let written = sealed.and_then(|nonces| buffers.iter().zip(nonces).try_for_each(|(b, nonce)| put(b, nonce)));
        if written.is_err() || ended {
            break written;
        }
    };
    buffers.iter_mut().for_each(Zeroize::zeroize);
    result?;
    if expected.is_some_and(|n| n != size) {
        return Err(changed());
    }
    Ok(size)
}

/// The portable `.ctnr` file: a plain header, then the encrypted file unchanged.
const MAGIC: [u8; 6] = *b"CNTR\0\x01";
const MAX_CTNR_HEADER: u32 = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub(crate) struct CtnrHeader {
    pub id: String,
    pub name: String,
    pub algo: String,
    pub kdf: String,
    pub kdf_params: KdfParams,
    pub hint: Option<String>,
    pub tags: Option<String>,
    pub file_count: u32,
    pub total_size: u64,
    pub created_at: String,
    pub modified_at: String,
    pub blob_sha256: String,
    #[serde(default = "one")]
    pub format_version: u8,
}

fn one() -> u8 {
    1
}

impl CtnrHeader {
    pub fn write(&self, out: &mut dyn Write) -> Result<()> {
        let json = serde_json::to_vec(self).map_err(|e| Error::invalid(e.to_string()))?;
        let len = u32::try_from(json.len()).map_err(|_| Error::invalid("The container's details are too long."))?;
        out.write_all(&MAGIC)?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(&json)?;
        Ok(())
    }

    pub fn read(source: &mut dyn Read) -> Result<Self> {
        let bad = || Error::invalid("This isn't a Cryptainer file, or it's incomplete.");
        let mut start = [0; 10];
        source.read_exact(&mut start).map_err(|_| bad())?;
        let mut len = [0; 4];
        len.copy_from_slice(&start[6..]);
        let len = u32::from_le_bytes(len);
        if start[..6] != MAGIC || len > MAX_CTNR_HEADER {
            return Err(bad());
        }
        let mut json = Vec::new();
        source.take(u64::from(len)).read_to_end(&mut json)?;
        serde_json::from_slice(&json).map_err(|_| bad())
    }
}

/// Copy the rest of a stream, returning its SHA-256.
pub(crate) fn copy_hashed(from: &mut dyn Read, to: &mut dyn Write, ctl: &Ctl) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buf = vec![0; CHUNK];
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(hex::encode(hash.finalize())),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        hash.update(&buf[..n]);
        to.write_all(&buf[..n])?;
        ctl.add(n as u64)?;
    }
}

/// Write, then prove the result opens and every byte authenticates.
pub(crate) fn write_checked(
    out: &mut File,
    cipher: Arc<Cipher>,
    salt: &[u8; SALT],
    items: Vec<Item>,
    ctl: &Ctl,
) -> Result<(Blob, String)> {
    let planned: u64 = items
        .iter()
        .map(|i| match i {
            Item::New { source, .. } => source.size.unwrap_or(0),
            Item::Keep { from, index } => from.meta(*index).size,
        })
        .sum();
    ctl.begin(planned.saturating_mul(2), items.len());
    write(out, &cipher, salt, items, ctl)?;
    ctl.stage(Stage::Checking);
    let blob = Blob::open(out.try_clone()?, cipher)?;
    if blob.salt != *salt {
        return Err(Error::Damaged); // nothing seals the salt, and without it the password is useless
    }
    let (sha, bad) = blob.check(ctl)?;
    if !bad.is_empty() {
        return Err(Error::Damaged);
    }
    out.sync_all()?;
    Ok((blob, sha))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn cipher() -> Arc<Cipher> {
        Arc::new(Cipher::new(Zeroizing::new([7; 32])))
    }

    fn file(bytes: &[u8]) -> File {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(bytes).unwrap();
        f
    }

    fn sealed(json: &str, body: &[u8]) -> Vec<u8> {
        let mut meta = json.as_bytes().to_vec();
        let nonce = cipher().seal(&mut meta).unwrap();
        let mut out = vec![1; SALT];
        out.extend((meta.len() as u32).to_le_bytes());
        out.extend(nonce);
        out.extend(meta);
        out.extend(body);
        out
    }

    #[test]
    fn any_cut_or_changed_header_is_an_error_not_a_crash() {
        let mut out = tempfile::tempfile().unwrap();
        let source = Source {
            name: "a".into(),
            mime: String::new(),
            size: Some(9),
            data: Box::new(Cursor::new(b"some data".to_vec())),
        };
        let items = vec![Item::New { id: "1".into(), source }];
        write(&mut out, &cipher(), &[1; SALT], items, &Ctl::default()).unwrap();
        let mut good = Vec::new();
        out.seek(SeekFrom::Start(0)).unwrap();
        out.read_to_end(&mut good).unwrap();
        assert!(Blob::open(file(&good), cipher()).unwrap().complete);
        let data_start = good.len() - 9 - TAG;
        for cut in 0..data_start {
            assert!(Blob::open(file(&good[..cut]), cipher()).is_err(), "cut at {cut}");
        }
        for i in SALT..data_start {
            let mut bad = good.clone();
            bad[i] ^= 0x80;
            assert!(Blob::open(file(&bad), cipher()).is_err(), "changed byte {i}");
        }
        assert!(!Blob::open(file(&good[..good.len() - 1]), cipher()).unwrap().complete);
        good.push(0);
        assert!(!Blob::open(file(&good), cipher()).unwrap().complete);
    }

    #[test]
    fn absurd_sizes_in_valid_metadata_are_refused_without_allocating() {
        let nonce = "[0,0,0,0,0,0,0,0,0,0,0,0]";
        let meta = |size: u64, chunks: &str| {
            let head = r#"{"version":2,"files":[{"id":"1","name":"a","mime":"","sha256":"","offset":0"#;
            format!("{head},\"data_nonce\":{nonce},\"size\":{size},\"chunks\":{chunks}}}]}}")
        };
        let chunk = |size: u64| format!("{{\"offset\":18446744073709551615,\"nonce\":{nonce},\"size\":{size}}}");
        for (size, chunks) in [
            (u64::MAX, "null".to_owned()),
            (u64::MAX, format!("[{}]", chunk(u64::MAX))),
            (1 << 40, format!("[{}]", chunk(1 << 40))),
            (5, format!("[{}]", chunk(4))),
            (3, format!("[{},{}]", chunk(u64::MAX - 1), chunk(5))),
        ] {
            let blob = file(&sealed(&meta(size, &chunks), b"tiny"));
            assert!(
                matches!(Blob::open(blob, cipher()), Err(Error::Damaged)),
                "{size} {chunks}"
            );
        }
        // Consistent sizes, but the data isn't there.
        for chunks in ["null".to_owned(), format!("[{}]", chunk(1 << 20))] {
            let size = if chunks == "null" { 1 << 40 } else { 1 << 20 };
            let blob = Blob::open(file(&sealed(&meta(size, &chunks), b"tiny")), cipher()).unwrap();
            assert!(!blob.complete);
            assert!(matches!(blob.read(0, 0, 10), Err(Error::Damaged)));
        }
        assert!(Blob::open(file(&sealed("{\"version\":2}", b"")), cipher()).is_err());
        assert!(Blob::open(file(&sealed("not json", b"")), cipher()).is_err());
    }
}
