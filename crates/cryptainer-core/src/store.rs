//! The container list (SQLite) and the encrypted files beside it.

use crate::crypto::KdfParams;
use crate::error::{Error, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ContainerMeta {
    pub id: String,
    pub name: String,
    pub algo: String,
    pub kdf_params: KdfParams,
    pub hint: Option<String>,
    pub tags: Option<String>,
    pub file_count: u32,
    pub total_size: u64,
    #[serde(skip)]
    pub blob_path: String,
    pub blob_sha256: String,
    pub created_at: String,
    pub modified_at: String,
    pub format_version: u8,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct AuditEvent {
    pub id: String,
    pub ts: String,
    pub action: String,
    pub container_id: Option<String>,
    pub container_name: Option<String>,
    pub details: Option<String>,
}

/// A job that was running when the app last ended.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct Interrupted {
    pub kind: String,
    pub name: String,
}

pub(crate) struct Store {
    pub db: SqlitePool,
    blobs: PathBuf,
    /// Held for the life of the app: a second copy could sweep our files.
    _lock: File,
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn number<T: TryFrom<i64>>(n: i64) -> Result<T> {
    T::try_from(n).map_err(|_| Error::Database("a stored number is out of range".into()))
}

fn signed(n: u64) -> Result<i64> {
    i64::try_from(n).map_err(|_| Error::invalid("The container is too large."))
}

fn meta(r: &sqlx::sqlite::SqliteRow) -> Result<ContainerMeta> {
    let params: String = r.try_get("kdf_params")?;
    Ok(ContainerMeta {
        id: r.try_get("id")?,
        name: r.try_get("name")?,
        algo: r.try_get("algo")?,
        kdf_params: serde_json::from_str(&params).map_err(|e| Error::Database(e.to_string()))?,
        hint: r.try_get("hint")?,
        tags: r.try_get("tags")?,
        file_count: number(r.try_get("file_count")?)?,
        total_size: number(r.try_get("total_size")?)?,
        blob_path: r.try_get("blob_path")?,
        blob_sha256: r.try_get("blob_sha256")?,
        created_at: r.try_get("created_at")?,
        modified_at: r.try_get("modified_at")?,
        format_version: number(r.try_get("format_version")?)?,
    })
}

impl Store {
    pub async fn open(dir: &Path) -> Result<Self> {
        let blobs = dir.join("blobs");
        std::fs::create_dir_all(&blobs)?;
        let lock = File::create(dir.join("cryptainer.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(Error::AlreadyOpen),
            // Android runs one process per app, so a missing file lock is safe there.
            Err(TryLockError::Error(e)) if e.kind() == std::io::ErrorKind::Unsupported => {}
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
        let path = dir.join("cryptainer.db");
        let existed = path.metadata().is_ok_and(|m| m.len() > 0);
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(std::time::Duration::from_secs(10));
        let db = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        if existed {
            backup_before_v2(&db, dir).await?;
        }
        sqlx::migrate!("./migrations")
            .run(&db)
            .await
            .map_err(|e| Error::Database(e.to_string()))?;
        let store = Self { db, blobs, _lock: lock };
        if existed {
            store.sweep().await?;
        }
        Ok(store)
    }

    /// Remove files left by jobs that never finished. Only ever touches names
    /// this version creates (`<uuid>.<random>.enc`) that no container uses.
    async fn sweep(&self) -> Result<()> {
        let rows = self.list().await?;
        if rows.is_empty() {
            return Ok(());
        }
        for entry in std::fs::read_dir(&self.blobs)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let ours = name
                .strip_suffix(".enc")
                .and_then(|n| n.split_once('.'))
                .is_some_and(|(id, tail)| {
                    Uuid::parse_str(id).is_ok() && tail.len() == 32 && tail.bytes().all(|b| b.is_ascii_hexdigit())
                });
            // Compare names, not paths: the data folder can move.
            let used = rows
                .iter()
                .any(|r| Path::new(&r.blob_path).file_name().is_some_and(|f| f == name));
            if ours && !used {
                // Failing to tidy up must not stop the app; it is tried again next start.
                if let Err(e) = std::fs::remove_file(entry.path()) {
                    eprintln!("could not remove a leftover file: {e}");
                }
            }
        }
        Ok(())
    }

    pub async fn list(&self) -> Result<Vec<ContainerMeta>> {
        let rows = sqlx::query("SELECT * FROM containers ORDER BY created_at DESC")
            .fetch_all(&self.db)
            .await?;
        rows.iter().map(meta).collect()
    }

    pub async fn find(&self, id: &str) -> Result<Option<ContainerMeta>> {
        let row = sqlx::query("SELECT * FROM containers WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.db)
            .await?;
        row.as_ref().map(meta).transpose()
    }

    pub async fn get(&self, id: &str) -> Result<ContainerMeta> {
        self.find(id).await?.ok_or(Error::NotFound)
    }

    pub async fn name_taken(&self, name: &str) -> Result<bool> {
        let row = sqlx::query("SELECT 1 FROM containers WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.db)
            .await?;
        Ok(row.is_some())
    }

    pub async fn insert(&self, m: &ContainerMeta) -> Result<()> {
        let params = serde_json::to_string(&m.kdf_params).map_err(|e| Error::Database(e.to_string()))?;
        sqlx::query(
            "INSERT INTO containers (id, name, algo, kdf, kdf_params, hint, tags, file_count, total_size,
             blob_path, blob_sha256, created_at, modified_at, format_version)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&m.id)
        .bind(&m.name)
        .bind(&m.algo)
        .bind(&m.kdf_params.kdf)
        .bind(params)
        .bind(&m.hint)
        .bind(&m.tags)
        .bind(i64::from(m.file_count))
        .bind(signed(m.total_size)?)
        .bind(&m.blob_path)
        .bind(&m.blob_sha256)
        .bind(&m.created_at)
        .bind(&m.modified_at)
        .bind(i64::from(m.format_version))
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// Point a container at new contents, only if nobody else changed it since.
    pub async fn replace(&self, old_path: &str, m: &ContainerMeta) -> Result<()> {
        let done = sqlx::query(
            "UPDATE containers SET blob_path = ?, blob_sha256 = ?, file_count = ?, total_size = ?,
             modified_at = ?, format_version = ? WHERE id = ? AND blob_path = ?",
        )
        .bind(&m.blob_path)
        .bind(&m.blob_sha256)
        .bind(i64::from(m.file_count))
        .bind(signed(m.total_size)?)
        .bind(&m.modified_at)
        .bind(i64::from(m.format_version))
        .bind(&m.id)
        .bind(old_path)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 1 {
            Ok(())
        } else {
            Err(Error::Busy)
        }
    }

    pub async fn set_tags(&self, id: &str, tags: Option<&str>) -> Result<()> {
        let done = sqlx::query("UPDATE containers SET tags = ? WHERE id = ?")
            .bind(tags)
            .bind(id)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 1 {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }

    pub async fn delete(&self, id: &str) -> Result<()> {
        let done = sqlx::query("DELETE FROM containers WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        if done.rows_affected() == 1 {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }

    /// Where a container's file is, even if the data folder was moved.
    pub fn locate(&self, m: &ContainerMeta) -> Result<PathBuf> {
        let stored = PathBuf::from(&m.blob_path);
        if stored.exists() {
            return Ok(stored);
        }
        let here = stored.file_name().map(|f| self.blobs.join(f)).filter(|p| p.exists());
        here.ok_or_else(|| Error::invalid("This container's encrypted file is missing from this device."))
    }

    /// Start a new encrypted file. It is removed again unless a row points to it.
    pub fn new_file(&self, id: &str) -> Result<NewFile> {
        let path = self.blobs.join(format!("{id}.{}.enc", Uuid::new_v4().simple()));
        let text = path
            .to_str()
            .ok_or_else(|| Error::invalid("The data folder's path has unsupported characters."))?
            .to_owned();
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        Ok(NewFile {
            file: options.open(&path)?,
            path,
            text,
            keep: false,
        })
    }

    /// Make a new file permanent, then switch the list over to it.
    pub async fn publish(&self, mut new: NewFile, m: &ContainerMeta, old_path: Option<&str>) -> Result<()> {
        #[cfg(unix)]
        File::open(&self.blobs)?.sync_all()?;
        // From here an unfinished update may still have been saved, so never
        // delete the file unless the list is known not to use it.
        new.keep = true;
        let result = match old_path {
            Some(old) => self.replace(old, m).await,
            None => self.insert(m).await,
        };
        if result.is_err() {
            if let Ok(row) = self.find(&m.id).await {
                new.keep = row.is_some_and(|r| r.blob_path == new.text);
            }
        }
        result
    }

    pub async fn record(&self, action: &str, id: Option<&str>, name: Option<&str>, details: Option<String>) {
        let result = sqlx::query(
            "INSERT INTO audit_log (id, ts, action, container_id, container_name, details) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(now())
        .bind(action)
        .bind(id)
        .bind(name)
        .bind(details)
        .execute(&self.db)
        .await;
        // The action itself already succeeded; losing its log line must not undo that.
        if let Err(e) = result {
            eprintln!("could not record activity: {e}");
        }
    }

    pub async fn events(&self, limit: u32) -> Result<Vec<AuditEvent>> {
        Ok(sqlx::query_as("SELECT * FROM audit_log ORDER BY ts DESC LIMIT ?")
            .bind(i64::from(limit))
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn job_started(&self, kind: &str, name: &str) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        sqlx::query("INSERT INTO jobs (id, kind, name, started_at) VALUES (?, ?, ?, ?)")
            .bind(&id)
            .bind(kind)
            .bind(name)
            .bind(now())
            .execute(&self.db)
            .await?;
        Ok(id)
    }

    pub async fn job_ended(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM jobs WHERE id = ?")
            .bind(id)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Jobs the last run never finished. Each is reported once.
    pub async fn take_interrupted(&self) -> Result<Vec<Interrupted>> {
        Ok(sqlx::query_as("DELETE FROM jobs RETURNING kind, name")
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn measured(&self, key: &str) -> Result<Option<f64>> {
        let row = sqlx::query("SELECT value FROM measurements WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.db)
            .await?;
        row.map(|r| r.try_get(0)).transpose().map_err(Into::into)
    }

    pub async fn measure(&self, key: &str, value: f64) -> Result<()> {
        if value.is_finite() && value > 0.0 {
            sqlx::query("INSERT INTO measurements VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = (value + excluded.value) / 2")
                .bind(key)
                .bind(value)
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }
}

/// Keep a copy of the list as it was before version 2 first changed it.
async fn backup_before_v2(db: &SqlitePool, dir: &Path) -> Result<()> {
    let copy = dir.join("cryptainer.before-v2.db");
    let migrated = sqlx::query("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'measurements'")
        .fetch_optional(db)
        .await?;
    if migrated.is_none() && !copy.exists() {
        let copy = copy
            .to_str()
            .ok_or_else(|| Error::invalid("The data folder's path has unsupported characters."))?;
        sqlx::query("VACUUM INTO ?").bind(copy).execute(db).await?;
    }
    Ok(())
}

pub(crate) struct NewFile {
    pub file: File,
    path: PathBuf,
    pub text: String,
    keep: bool,
}

impl Drop for NewFile {
    fn drop(&mut self) {
        if !self.keep {
            if let Err(e) = std::fs::remove_file(&self.path) {
                eprintln!("could not remove an unfinished file: {e}");
            }
        }
    }
}
