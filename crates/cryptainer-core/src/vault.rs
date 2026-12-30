//! Everything the app can do with containers.

use crate::crypto::{derive_key, random, Cipher, KdfParams};
use crate::ctl::{Ctl, Stage};
use crate::error::{Error, Result};
use crate::format::{self, copy_hashed, write_checked, Blob, CtnrHeader, Item, Opened, Source};
use crate::names;
use crate::store::{now, AuditEvent, ContainerMeta, Interrupted, NewFile, Store};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, Weak};
use std::time::Instant;
use tokio::sync::OwnedMutexGuard;
use uuid::Uuid;
use zeroize::Zeroizing;

pub type Password = Zeroizing<String>;

pub const MIN_PASSWORD: usize = 8;
const MAX_FILES: usize = 10_000;

pub struct CreateRequest {
    pub name: String,
    pub password: Password,
    pub kdf: KdfParams,
    pub hint: Option<String>,
    pub tags: Option<String>,
    pub files: Vec<Source>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct FileEntry {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    /// Unguessable name for the media address, valid until the container locks.
    pub token: String,
}

/// What an unlocked container holds.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Saved {
    pub container: ContainerMeta,
    pub files: Vec<FileEntry>,
    /// False when the encrypted file has been cut short or added to.
    pub complete: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CopyResult {
    pub file_id: String,
    pub name: String,
    pub written_path: Option<String>,
    pub bytes: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CheckReport {
    pub damaged: Vec<String>,
    /// The list disagreed with an intact container and was corrected.
    pub repaired: bool,
}

struct Session {
    open: RwLock<Open>,
    locked: AtomicBool,
}

#[derive(Clone)]
struct Open {
    blob: Arc<Blob>,
    /// Which file this is, to notice when another job has replaced it.
    path: String,
    tokens: HashMap<String, String>, // file id -> media token
}

impl Open {
    /// Files that stay keep their address, so a playing video isn't cut off.
    fn new(blob: Blob, path: String, mut old: HashMap<String, String>) -> Self {
        let tokens = blob
            .files()
            .map(|f| {
                (
                    f.id.clone(),
                    old.remove(&f.id).unwrap_or_else(|| hex::encode(random::<16>())),
                )
            })
            .collect();
        Self {
            blob: Arc::new(blob),
            path,
            tokens,
        }
    }
}

impl Session {
    fn open(&self) -> Result<Open> {
        if self.locked.load(SeqCst) {
            return Err(Error::Locked);
        }
        Ok(self.open.read().unwrap_or_else(|e| e.into_inner()).clone())
    }

    fn blob(&self) -> Result<Arc<Blob>> {
        self.open().map(|o| o.blob)
    }

    fn files(&self) -> Result<Vec<FileEntry>> {
        let open = self.open()?;
        Ok(open
            .blob
            .files()
            .map(|f| FileEntry {
                id: f.id.clone(),
                name: names::display(&f.name),
                mime: f.mime.clone(),
                size: f.size,
                token: open.tokens.get(&f.id).cloned().unwrap_or_default(),
            })
            .collect())
    }

    fn replace(&self, blob: Blob, path: String) {
        let mut open = self.open.write().unwrap_or_else(|e| e.into_inner());
        let old = std::mem::take(&mut open.tokens);
        *open = Open::new(blob, path, old);
    }
}

pub struct Vault {
    store: Store,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    /// Goes up each time everything locks, so an unlock under way then can't finish after it.
    locks: AtomicU64,
    writers: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

/// Run heavy work off the async threads.
async fn heavy<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Error::invalid("Something went wrong inside Cryptainer. Nothing was changed."))?
}

fn canonical(id: &str) -> Result<String> {
    Uuid::parse_str(id)
        .map(|u| u.to_string())
        .map_err(|_| Error::invalid("This container has an invalid ID."))
}

fn optional(text: Option<String>, max: usize, what: &str) -> Result<Option<String>> {
    match text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) {
        Some(t) if t.len() > max => Err(Error::invalid(format!("The {what} is too long."))),
        t => Ok(t),
    }
}

fn count(files: usize) -> Result<u32> {
    u32::try_from(files).map_err(|_| Error::Damaged)
}

/// Only for adding files. Older versions had no limit, and what they made must open.
fn room_for(files: usize) -> Result<()> {
    if files > MAX_FILES {
        return Err(Error::invalid("A container can hold up to 10,000 files."));
    }
    Ok(())
}

impl Vault {
    /// Open the vault folder, creating it the first time.
    pub async fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            store: Store::open(dir).await?,
            sessions: Mutex::default(),
            locks: AtomicU64::default(),
            writers: Mutex::default(),
        })
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn session(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions().get(id).cloned().ok_or(Error::Locked)
    }

    /// The only way to change a container. A second change is refused, not queued.
    fn writer(&self, id: &str) -> Result<OwnedMutexGuard<()>> {
        let lock = self
            .writers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(id.to_owned())
            .or_default()
            .clone();
        lock.try_lock_owned().map_err(|_| Error::Busy)
    }

    pub async fn list(&self) -> Result<Vec<ContainerMeta>> {
        self.store.list().await
    }

    pub async fn events(&self, limit: u32) -> Result<Vec<AuditEvent>> {
        self.store.events(limit.min(1000)).await
    }

    pub async fn take_interrupted(&self) -> Result<Vec<Interrupted>> {
        self.store.take_interrupted().await
    }

    pub async fn job_started(&self, kind: &str, name: &str) -> Result<String> {
        self.store.job_started(kind, name).await
    }

    pub async fn job_ended(&self, id: &str) -> Result<()> {
        self.store.job_ended(id).await
    }

    /// Refuse bad input before any slow work starts.
    pub async fn validate(&self, name: &str, password: &str, kdf: &KdfParams, files: usize) -> Result<()> {
        if name.trim().is_empty() || name.trim().len() > 256 {
            return Err(Error::invalid("Give the container a name of up to 256 characters."));
        }
        if password.chars().count() < MIN_PASSWORD {
            return Err(Error::invalid("Use a password of at least 8 characters."));
        }
        kdf.validate()?;
        if files == 0 {
            return Err(Error::invalid("Add at least one file."));
        }
        room_for(files)?;
        if self.store.name_taken(name.trim()).await? {
            return Err(Error::invalid("You already have a container with this name."));
        }
        Ok(())
    }

    pub async fn create(&self, r: CreateRequest, ctl: Arc<Ctl>) -> Result<ContainerMeta> {
        self.validate(&r.name, &r.password, &r.kdf, r.files.len()).await?;
        let hint = optional(r.hint, 256, "hint")?;
        let tags = optional(r.tags, 1024, "list of tags")?;
        let id = Uuid::new_v4().to_string();
        let _writer = self.writer(&id)?;
        let mut new = self.store.new_file(&id)?;
        let (files, password, kdf) = (r.files, r.password, r.kdf.clone());
        let started = Instant::now();
        let (new, blob, sha, derive) = heavy(move || {
            let salt = random();
            let cipher = Arc::new(Cipher::new(derive_key(&password, &salt, &kdf)?));
            let derive = started.elapsed().as_secs_f64();
            ctl.check()?;
            let items = files
                .into_iter()
                .map(|source| Item::New {
                    id: Uuid::new_v4().to_string(),
                    source,
                })
                .collect();
            let (blob, sha) = write_checked(&mut new.file, cipher, &salt, items, &ctl)?;
            Ok((new, blob, sha, derive))
        })
        .await?;
        let time = now();
        let meta = ContainerMeta {
            id,
            name: r.name.trim().to_owned(),
            algo: "AES-GCM-256".into(),
            kdf_params: r.kdf,
            hint,
            tags,
            file_count: count(blob.files().count())?,
            total_size: blob.work(),
            blob_path: new.text.clone(),
            blob_sha256: sha,
            created_at: time.clone(),
            modified_at: time,
            format_version: 2,
        };
        self.store.publish(new, &meta, None).await?;
        self.learn(
            derive,
            &meta.kdf_params,
            meta.total_size,
            started.elapsed().as_secs_f64() - derive,
        )
        .await;
        self.store
            .record("create", Some(&meta.id), Some(&meta.name), None)
            .await;
        Ok(meta)
    }

    /// Remember how fast this device was, for later estimates.
    async fn learn(&self, derive: f64, kdf: &KdfParams, bytes: u64, seconds: f64) {
        let mut result = self.store.measure("derive_cost_per_s", kdf.cost() / derive).await;
        // Small jobs mostly measure overhead.
        if bytes > 8 << 20 {
            result = result.and(self.store.measure("lock_bytes_per_s", bytes as f64 / seconds).await);
        }
        if let Err(e) = result {
            eprintln!("could not save a speed measurement: {e}");
        }
    }

    /// Seconds to lock this much, from speeds measured on this device.
    pub async fn estimate(&self, bytes: u64, kdf: KdfParams) -> Result<f64> {
        kdf.validate()?;
        let known = (
            self.store.measured("derive_cost_per_s").await?,
            self.store.measured("lock_bytes_per_s").await?,
        );
        let (derive, lock) = match known {
            (Some(derive), Some(lock)) => (derive, lock),
            _ => {
                let mut new = self.store.new_file(&Uuid::new_v4().to_string())?;
                let sample = KdfParams {
                    kdf: "argon2id".into(),
                    memory_kb: Some(16384),
                    iterations: 1,
                    parallelism: Some(1),
                };
                let cost = sample.cost();
                let (derive, lock) = heavy(move || {
                    const SAMPLE: usize = 32 << 20;
                    let salt = random();
                    let start = Instant::now();
                    let cipher = Arc::new(Cipher::new(derive_key("speed test", &salt, &sample)?));
                    let derive = cost / start.elapsed().as_secs_f64();
                    let start = Instant::now();
                    let data = Box::new(std::io::repeat(0x5a).take(SAMPLE as u64));
                    let source = Source {
                        name: "speed test".into(),
                        mime: String::new(),
                        size: Some(SAMPLE as u64),
                        data,
                    };
                    write_checked(
                        &mut new.file,
                        cipher,
                        &salt,
                        vec![Item::New { id: "0".into(), source }],
                        &Ctl::default(),
                    )?;
                    Ok((derive, SAMPLE as f64 / start.elapsed().as_secs_f64()))
                })
                .await?;
                self.store.measure("derive_cost_per_s", derive).await?;
                self.store.measure("lock_bytes_per_s", lock).await?;
                (known.0.unwrap_or(derive), known.1.unwrap_or(lock))
            }
        };
        Ok(kdf.cost() / derive + bytes as f64 / lock)
    }

    /// Unlock. Takes the same time for any size: only the list of files is read.
    /// Contents are authenticated piece by piece when used.
    pub async fn unlock(&self, id: &str, password: Password, ctl: Arc<Ctl>) -> Result<Saved> {
        let locks = self.locks.load(SeqCst);
        let mut meta = self.store.get(id).await?;
        // Format 1 is rewritten on unlock, so it needs the same protection as an edit.
        let mut _writer = None;
        if meta.format_version == 1 {
            _writer = Some(self.writer(id)?);
            meta = self.store.get(id).await?;
        }
        let mut file = File::open(self.store.locate(&meta)?);
        if file.is_err() {
            // An edit may have replaced it between those two lines.
            meta = self.store.get(id).await?;
            file = File::open(self.store.locate(&meta)?);
        }
        let file = file?;
        let (kdf, label) = (meta.kdf_params.clone(), meta.format_version);
        let stop = ctl.clone();
        let opened = heavy(move || {
            let opened = format::open(file, &password, &kdf, label)?;
            stop.check()?;
            Ok(opened)
        })
        .await?;
        let blob = match opened {
            Opened::V2(blob) => {
                let (files, size) = (count(blob.files().count())?, blob.work());
                if (meta.file_count, meta.total_size, meta.format_version) != (files, size, 2) {
                    // An old version stopped between writing the file and the list.
                    let old = meta.blob_path.clone();
                    (meta.file_count, meta.total_size, meta.format_version) = (files, size, 2);
                    self.store.replace(&old, &meta).await?;
                }
                blob
            }
            Opened::V1(files, cipher, salt) => {
                let mut new = self.store.new_file(id)?;
                let old = std::mem::take(&mut meta.blob_path);
                let old_file = self.store.locate(&ContainerMeta {
                    blob_path: old.clone(),
                    ..meta.clone()
                })?;
                let (new, blob, sha) = heavy(move || {
                    let items = files.into_iter().map(|(id, source)| Item::New { id, source }).collect();
                    let (blob, sha) = write_checked(&mut new.file, cipher, &salt, items, &ctl)?;
                    Ok((new, blob, sha))
                })
                .await?;
                self.switch(&mut meta, new, &blob, sha, &old, &old_file).await?;
                blob
            }
        };
        // A save may have finished while the password was checked. Show its result.
        let mut blob = blob;
        let latest = self.store.get(id).await?;
        if latest.blob_path != meta.blob_path {
            blob = Blob::open(File::open(self.store.locate(&latest)?)?, blob.cipher.clone())?;
            meta = latest;
        }
        let open = RwLock::new(Open::new(blob, meta.blob_path.clone(), HashMap::new()));
        let session = Arc::new(Session {
            open,
            locked: AtomicBool::new(false),
        });
        let saved = Saved {
            complete: session.blob()?.complete,
            files: session.files()?,
            container: meta,
        };
        {
            let mut sessions = self.sessions();
            if self.locks.load(SeqCst) != locks {
                return Err(Error::Locked);
            }
            if let Some(old) = sessions.insert(id.to_owned(), session) {
                old.locked.store(true, SeqCst);
            }
        }
        self.store
            .record("unlock", Some(id), Some(&saved.container.name), None)
            .await;
        Ok(saved)
    }

    /// Move a container over to a finished new file and drop the old one.
    async fn switch(
        &self,
        meta: &mut ContainerMeta,
        new: NewFile,
        blob: &Blob,
        sha: String,
        old: &str,
        old_file: &Path,
    ) -> Result<()> {
        meta.blob_path = new.text.clone();
        meta.blob_sha256 = sha;
        meta.file_count = count(blob.files().count())?;
        meta.total_size = blob.work();
        meta.modified_at = now();
        meta.format_version = 2;
        self.store.publish(new, meta, Some(old)).await?;
        remove_old(old_file);
        Ok(())
    }

    /// Wipe the key. Anything still reading finishes with an error or its last piece.
    pub async fn lock(&self, id: &str) {
        let session = self.sessions().remove(id);
        if let Some(s) = session {
            s.locked.store(true, SeqCst);
            s.open.read().unwrap_or_else(|e| e.into_inner()).blob.clear_cache();
            let name = self.store.get(id).await.ok().map(|m| m.name);
            self.store.record("lock", Some(id), name.as_deref(), None).await;
        }
    }

    pub async fn lock_all(&self) {
        let ids: Vec<String> = {
            let sessions = self.sessions();
            self.locks.fetch_add(1, SeqCst);
            sessions.keys().cloned().collect()
        };
        for id in ids {
            self.lock(&id).await;
        }
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.sessions().contains_key(id)
    }

    pub fn files(&self, id: &str) -> Result<Vec<FileEntry>> {
        self.session(id)?.files()
    }

    /// Part of a file. Only the pieces that hold it are decrypted.
    pub async fn read(&self, id: &str, file_id: &str, at: u64, len: usize) -> Result<Zeroizing<Vec<u8>>> {
        let session = self.session(id)?;
        let blob = session.blob()?;
        let index = blob.index(file_id)?;
        heavy(move || read_live(&session, &blob, index, at, len)).await
    }

    /// Find a file by its media address.
    pub fn media(&self, token: &str) -> Result<Media> {
        for session in self.sessions().values() {
            let Open { blob, tokens, .. } = session.open()?;
            if let Some((file, _)) = tokens.iter().find(|(_, t)| *t == token) {
                let index = blob.index(file)?;
                let meta = blob.meta(index);
                return Ok(Media {
                    name: meta.name.clone(),
                    size: meta.size,
                    index,
                    blob,
                    session: Arc::downgrade(session),
                });
            }
        }
        Err(Error::NotFound)
    }

    /// Remove and add files. The old version stays in place until the new one is proven.
    pub async fn edit(
        &self,
        id: &str,
        password: Password,
        remove: Vec<String>,
        add: Vec<Source>,
        ctl: Arc<Ctl>,
    ) -> Result<Saved> {
        let _writer = self.writer(id)?;
        let Open { blob, path, .. } = self.session(id)?.open()?;
        let mut meta = self.store.get(id).await?;
        if path != meta.blob_path {
            // Unlocked while an earlier edit was still saving, so this is the old version.
            self.lock(id).await;
            return Err(Error::Locked);
        }
        let kept: Vec<usize> = blob
            .files()
            .enumerate()
            .filter(|(_, f)| !remove.contains(&f.id))
            .map(|(i, _)| i)
            .collect();
        if blob.files().count() - kept.len() != remove.iter().collect::<std::collections::HashSet<_>>().len() {
            return Err(Error::NotFound);
        }
        if !add.is_empty() {
            room_for(kept.len() + add.len())?;
        }
        if kept.len() + add.len() == 0 {
            return Err(Error::invalid(
                "A container needs at least one file. Delete the container instead.",
            ));
        }
        let old_file = self.store.locate(&meta)?;
        let mut new = self.store.new_file(id)?;
        let kdf = meta.kdf_params.clone();
        let added = add.len();
        let (new, blob, sha) = heavy(move || {
            if !blob.cipher.same_key(&derive_key(&password, &blob.salt, &kdf)?) {
                return Err(Error::WrongPassword);
            }
            ctl.check()?;
            let items = kept
                .into_iter()
                .map(|index| Item::Keep { from: &blob, index })
                .chain(add.into_iter().map(|source| Item::New {
                    id: Uuid::new_v4().to_string(),
                    source,
                }))
                .collect();
            let (written, sha) = write_checked(&mut new.file, blob.cipher.clone(), &blob.salt, items, &ctl)?;
            Ok((new, written, sha))
        })
        .await?;
        let old = meta.blob_path.clone();
        self.switch(&mut meta, new, &blob, sha, &old, &old_file).await?;
        let complete = blob.complete;
        let details = serde_json::json!({ "added": added, "removed": remove.len() }).to_string();
        self.store
            .record("edit", Some(id), Some(&meta.name), Some(details))
            .await;
        // It may have locked itself meanwhile; then the changes are saved but not shown.
        let files = match self.session(id) {
            Ok(session) => {
                session.replace(blob, meta.blob_path.clone());
                session.files().unwrap_or_default()
            }
            Err(_) => Vec::new(),
        };
        Ok(Saved {
            container: meta,
            files,
            complete,
        })
    }

    pub async fn set_tags(&self, id: &str, tags: Option<String>) -> Result<()> {
        self.store
            .set_tags(id, optional(tags, 1024, "list of tags")?.as_deref())
            .await
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let _writer = self.writer(id)?;
        let meta = self.store.get(id).await?;
        let file = self.store.locate(&meta).ok();
        self.lock(id).await;
        self.store.delete(id).await?;
        if let Some(file) = file {
            // Gone from the list already, so say so if the data could not be removed.
            std::fs::remove_file(&file).map_err(|e| {
                Error::invalid(format!(
                    "Removed from the list, but its encrypted file could not be deleted: {e}"
                ))
            })?;
        }
        self.store.record("delete", Some(id), Some(&meta.name), None).await;
        Ok(())
    }

    /// Write a `.ctnr` copy. The caller removes the output if this fails.
    pub async fn export(&self, id: &str, mut out: File, ctl: Arc<Ctl>) -> Result<()> {
        let _writer = self.writer(id)?;
        let meta = self.store.get(id).await?;
        let mut file = File::open(self.store.locate(&meta)?)?;
        let m = meta.clone();
        heavy(move || {
            ctl.begin(file.metadata()?.len(), 1);
            ctl.file(0, &m.name);
            CtnrHeader {
                kdf: m.kdf_params.kdf.clone(),
                id: m.id,
                name: m.name,
                algo: m.algo,
                kdf_params: m.kdf_params,
                hint: m.hint,
                tags: m.tags,
                file_count: m.file_count,
                total_size: m.total_size,
                created_at: m.created_at,
                modified_at: m.modified_at,
                blob_sha256: m.blob_sha256.clone(),
                format_version: m.format_version,
            }
            .write(&mut out)?;
            if copy_hashed(&mut file, &mut out, &ctl)? != m.blob_sha256 {
                return Err(Error::invalid(
                    "This container doesn't match its record. Unlock it and use Check container, then export again.",
                ));
            }
            // Android's document providers can refuse this; the copy itself is complete.
            match out.sync_all() {
                Err(e)
                    if !matches!(
                        e.kind(),
                        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported
                    ) =>
                {
                    Err(e.into())
                }
                _ => Ok(()),
            }
        })
        .await?;
        self.store.record("export", Some(id), Some(&meta.name), None).await;
        Ok(())
    }

    pub async fn import(
        &self,
        mut source: Box<dyn Read + Send>,
        size: Option<u64>,
        ctl: Arc<Ctl>,
    ) -> Result<ContainerMeta> {
        let (header, source) = heavy(move || Ok((CtnrHeader::read(&mut *source)?, source))).await?;
        let id = canonical(&header.id)?;
        header.kdf_params.validate()?;
        if !matches!(header.format_version, 1 | 2) {
            return Err(Error::invalid("This file was made by a newer version of Cryptainer."));
        }
        let _writer = self.writer(&id)?;
        if self.store.find(&id).await?.is_some() {
            return Err(Error::invalid("This container is already in your vault."));
        }
        let mut new = self.store.new_file(&id)?;
        let (expected, name) = (header.blob_sha256.to_ascii_lowercase(), names::display(&header.name));
        let shown = name.clone();
        let mut source = source;
        let new = heavy(move || {
            ctl.begin(size.unwrap_or(0), 1);
            ctl.file(0, &shown);
            if copy_hashed(&mut *source, &mut new.file, &ctl)? != expected {
                return Err(Error::invalid(
                    "This file is damaged or incomplete, so it wasn't imported.",
                ));
            }
            new.file.sync_all()?;
            Ok(new)
        })
        .await?;
        let clean = |t: Option<String>, max: usize| t.map(|t| names::display(&t).chars().take(max).collect::<String>());
        let name: String = name.trim().chars().take(256).collect();
        let meta = ContainerMeta {
            id,
            name: if name.is_empty() {
                "Imported container".into()
            } else {
                name
            },
            algo: "AES-GCM-256".into(),
            kdf_params: header.kdf_params,
            hint: clean(header.hint, 256),
            tags: clean(header.tags, 1024),
            file_count: header.file_count,
            total_size: header.total_size.min(i64::MAX as u64),
            blob_path: new.text.clone(),
            blob_sha256: header.blob_sha256.to_ascii_lowercase(),
            created_at: valid_time(header.created_at),
            modified_at: valid_time(header.modified_at),
            format_version: header.format_version,
        };
        self.store.publish(new, &meta, None).await?;
        self.store
            .record("import", Some(&meta.id), Some(&meta.name), None)
            .await;
        Ok(meta)
    }

    /// Authenticate everything in an unlocked container.
    pub async fn check(&self, id: &str, ctl: Arc<Ctl>) -> Result<CheckReport> {
        let _writer = self.writer(id)?;
        let Open { blob, path, .. } = self.session(id)?.open()?;
        let mut meta = self.store.get(id).await?;
        if path != meta.blob_path {
            self.lock(id).await;
            return Err(Error::Locked);
        }
        let checked = blob.clone();
        let (sha, bad) = heavy(move || {
            ctl.begin(checked.work(), checked.files().count());
            ctl.stage(Stage::Checking);
            checked.check(&ctl)
        })
        .await?;
        let damaged: Vec<String> = bad.iter().map(|i| names::display(&blob.meta(*i).name)).collect();
        let repaired = damaged.is_empty() && sha != meta.blob_sha256;
        if repaired {
            let old = meta.blob_path.clone();
            meta.blob_sha256 = sha;
            self.store.replace(&old, &meta).await?;
        }
        let details = serde_json::json!({ "damaged": damaged.len(), "repaired": repaired }).to_string();
        self.store
            .record("check", Some(id), Some(&meta.name), Some(details))
            .await;
        Ok(CheckReport { damaged, repaired })
    }

    /// Save decrypted copies into a folder. One bad file doesn't stop the rest.
    pub async fn save_copies(
        &self,
        id: &str,
        file_ids: Vec<String>,
        folder: PathBuf,
        ctl: Arc<Ctl>,
    ) -> Result<Vec<CopyResult>> {
        self.copy_out(id, file_ids, ctl, move |name| new_in_folder(&folder, name))
            .await
    }

    /// Save decrypted copies wherever `create` makes a file. It gets a safe name.
    pub async fn copy_out<S: Sink>(
        &self,
        id: &str,
        file_ids: Vec<String>,
        ctl: Arc<Ctl>,
        create: impl Fn(&str) -> Result<S> + Send + 'static,
    ) -> Result<Vec<CopyResult>> {
        let blob = self.session(id)?.blob()?;
        let results = heavy(move || {
            let sizes = file_ids
                .iter()
                .filter_map(|f| blob.index(f).ok())
                .map(|i| blob.meta(i).size);
            ctl.begin(sizes.sum(), file_ids.len());
            let mut results = Vec::with_capacity(file_ids.len());
            for (i, file_id) in file_ids.into_iter().enumerate() {
                let Ok(index) = blob.index(&file_id) else {
                    let error = Some("This file is no longer in the container.".into());
                    results.push(CopyResult {
                        file_id,
                        name: String::new(),
                        written_path: None,
                        bytes: 0,
                        error,
                    });
                    continue;
                };
                let meta = blob.meta(index);
                let name = names::file_name(&meta.name);
                ctl.file(i, &name);
                let written = create(&name).and_then(|mut sink| match blob.copy(index, sink.writer(), &ctl) {
                    Ok(()) => sink.finish(),
                    Err(e) => {
                        sink.discard();
                        Err(e)
                    }
                });
                let (written_path, bytes, error) = match written {
                    Ok(path) => (Some(path), meta.size, None),
                    Err(Error::Stopped) => return Err(Error::Stopped),
                    Err(e) => (None, 0, Some(e.to_string())),
                };
                results.push(CopyResult {
                    file_id,
                    name,
                    written_path,
                    bytes,
                    error,
                });
            }
            Ok(results)
        })
        .await?;
        let failed = results.iter().filter(|r| r.error.is_some()).count();
        let details = serde_json::json!({ "count": results.len() - failed, "failed": failed }).to_string();
        let name = self.store.get(id).await.ok().map(|m| m.name);
        self.store
            .record("download", Some(id), name.as_deref(), Some(details))
            .await;
        Ok(results)
    }
}

fn read_live(session: &Session, blob: &Blob, index: usize, at: u64, len: usize) -> Result<Zeroizing<Vec<u8>>> {
    let data = blob.read(index, at, len)?;
    if session.locked.load(SeqCst) {
        blob.clear_cache();
        return Err(Error::Locked);
    }
    Ok(data)
}

fn valid_time(time: String) -> String {
    if chrono::DateTime::parse_from_rfc3339(&time).is_ok() {
        time
    } else {
        now()
    }
}

fn remove_old(path: &Path) {
    // The new version is already saved. New-style leftovers are swept at next start.
    if let Err(e) = std::fs::remove_file(path) {
        eprintln!("could not remove a replaced file: {e}");
    }
}

/// A file being streamed to a player. Stops working when the container locks.
pub struct Media {
    pub name: String,
    pub size: u64,
    index: usize,
    blob: Arc<Blob>,
    session: Weak<Session>,
}

impl Media {
    /// Blocking; call it off the main thread.
    pub fn read(&self, at: u64, len: usize) -> Result<Zeroizing<Vec<u8>>> {
        let session = self.session.upgrade().ok_or(Error::Locked)?;
        session.blob()?;
        read_live(&session, &self.blob, self.index, at, len)
    }
}

/// Somewhere a decrypted copy is written.
pub trait Sink {
    fn writer(&mut self) -> &mut dyn Write;
    /// Make it permanent and say where it is.
    fn finish(self) -> Result<String>;
    fn discard(self);
}

pub struct FolderFile {
    file: File,
    part: PathBuf,
    folder: PathBuf,
    name: String,
}

fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = names::split(name);
    if n == 0 {
        name.to_owned()
    } else {
        format!("{stem} ({n}){ext}")
    }
}

fn new_in_folder(folder: &Path, name: &str) -> Result<FolderFile> {
    let part = folder.join(format!("{name}.{}.part", hex::encode(random::<4>())));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    Ok(FolderFile {
        file: options.open(&part)?,
        part,
        folder: folder.to_owned(),
        name: name.to_owned(),
    })
}

impl Sink for FolderFile {
    fn writer(&mut self) -> &mut dyn Write {
        &mut self.file
    }

    fn finish(self) -> Result<String> {
        let Self {
            file,
            part,
            folder,
            name,
        } = self;
        let result = file.sync_all().map_err(Error::from).and_then(|()| {
            drop(file); // Windows won't rename an open file
            place(&part, &folder, &name)
        });
        if result.is_err() {
            remove_partial(&part);
        }
        result
    }

    fn discard(self) {
        let Self { file, part, .. } = self;
        drop(file);
        remove_partial(&part);
    }
}

/// Move a finished copy to its name, or the next free `name (n).ext`.
fn place(part: &Path, folder: &Path, name: &str) -> Result<String> {
    for n in 0..10_000 {
        let path = folder.join(numbered(name, n));
        // Claim the name first: a rename alone would replace an existing file.
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(claimed) => drop(claimed),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
        if let Err(e) = std::fs::rename(part, &path) {
            remove_partial(&path);
            return Err(e.into());
        }
        return Ok(path.to_string_lossy().into_owned());
    }
    Err(Error::invalid("Too many files with this name in the folder."))
}

fn remove_partial(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        eprintln!("could not remove a partial copy: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Version 1.0.0 had no limit on the number of files.
    #[tokio::test]
    async fn more_files_than_we_allow_today_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path()).await.unwrap();
        let empty = || Source {
            name: "f".into(),
            mime: String::new(),
            size: Some(0),
            data: Box::new(std::io::empty()),
        };
        let kdf = KdfParams {
            kdf: "argon2id".into(),
            memory_kb: Some(64),
            iterations: 1,
            parallelism: Some(1),
        };
        let password = || Password::from("long enough".to_owned());
        let request = CreateRequest {
            name: "a".into(),
            password: password(),
            kdf: kdf.clone(),
            hint: None,
            tags: None,
            files: vec![empty()],
        };
        let mut meta = v.create(request, Arc::default()).await.unwrap();
        let mut new = v.store.new_file(&meta.id).unwrap();
        let salt = random();
        let cipher = Arc::new(Cipher::new(derive_key("long enough", &salt, &kdf).unwrap()));
        let items = (0..=MAX_FILES).map(|i| Item::New {
            id: i.to_string(),
            source: empty(),
        });
        let (_, sha) = write_checked(&mut new.file, cipher, &salt, items.collect(), &Ctl::default()).unwrap();
        let old = std::mem::replace(&mut meta.blob_path, new.text.clone());
        meta.blob_sha256 = sha;
        v.store.publish(new, &meta, Some(&old)).await.unwrap();

        let opened = v.unlock(&meta.id, password(), Arc::default()).await.unwrap();
        assert_eq!(opened.files.len(), MAX_FILES + 1);
        let id = meta.id;
        let more = v.edit(&id, password(), vec![], vec![empty()], Arc::default()).await;
        assert!(more.is_err(), "but it can't grow");
        let fewer = v.edit(&id, password(), vec!["0".into()], vec![], Arc::default()).await;
        assert_eq!(fewer.unwrap().files.len(), MAX_FILES);
    }
}
