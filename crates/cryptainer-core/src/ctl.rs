//! Shared state of one running job: what it reports and whether it should stop.

use crate::error::{Error, Result};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Preparing,
    Working,
    Checking,
}

/// Progress counts work, not just bytes read: a container is written once and
/// checked once, so a write job of N bytes has 2N to do.
#[derive(Default)]
pub struct Ctl {
    stop: AtomicBool,
    batch: AtomicBool,
    stage: AtomicU8,
    done: AtomicU64,
    total: AtomicU64,
    file: AtomicU64,
    files: AtomicU64,
    name: Mutex<String>,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub stage: Stage,
    pub done: u64,
    pub total: u64,
    pub files_done: u64,
    pub files: u64,
    pub file_name: String,
}

impl Ctl {
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }

    pub fn check(&self) -> Result<()> {
        if self.stop.load(Relaxed) {
            return Err(Error::Stopped);
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            stage: match self.stage.load(Relaxed) {
                0 => Stage::Preparing,
                1 => Stage::Working,
                _ => Stage::Checking,
            },
            done: self.done.load(Relaxed),
            total: self.total.load(Relaxed),
            files_done: self.file.load(Relaxed),
            files: self.files.load(Relaxed),
            file_name: self.name.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    /// Report several operations as one, so progress doesn't restart for each.
    pub fn batch(&self, total: u64, files: usize) {
        self.begin(total, files);
        self.batch.store(true, Relaxed);
    }

    pub fn batch_item(&self, index: usize) {
        self.file.store(index as u64, Relaxed);
    }

    pub(crate) fn stage(&self, stage: Stage) {
        self.stage.store(stage as u8, Relaxed);
    }

    pub(crate) fn begin(&self, total: u64, files: usize) {
        if self.batch.load(Relaxed) {
            return;
        }
        self.done.store(0, Relaxed);
        self.total.store(total, Relaxed);
        self.file.store(0, Relaxed);
        self.files.store(files as u64, Relaxed);
        self.stage(Stage::Working);
    }

    pub(crate) fn file(&self, index: usize, name: &str) {
        if !self.batch.load(Relaxed) {
            self.file.store(index as u64, Relaxed);
        }
        *self.name.lock().unwrap_or_else(|e| e.into_inner()) = name.to_owned();
    }

    /// Record finished work, and stop here if asked to.
    pub(crate) fn add(&self, bytes: u64) -> Result<()> {
        self.done.fetch_add(bytes, Relaxed);
        self.check()
    }
}
