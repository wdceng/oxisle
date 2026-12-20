//! A lock file held by one process at a time (flock): freed by the kernel
//! on any way out, a crash or a KILL too.

use std::{
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result};

use crate::steps::{self, TICK};

/// The CI's own folder in a checkout: its locks, outputs and builds.
pub fn ci_dir(root: &Path) -> PathBuf {
    root.join("target/ci")
}

/// The lock a run holds, which the watcher reads.
pub fn run_lock(root: &Path) -> PathBuf {
    ci_dir(root).join("run.lock")
}

/// A lock held until dropped.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

impl Lock {
    /// Whether another process holds the lock at `path` now.
    pub fn is_held(path: &Path) -> Result<bool> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .with_context(|| format!("{} not opened", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => {
                Err(error).with_context(|| format!("{} not locked", path.display()))
            }
        }
    }

    /// The lock at `path`, waited for; `None` where a TERM, an INT or a HUP came
    /// first.
    pub fn wait(path: &Path) -> Result<Option<Self>> {
        steps::watch_signals()?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .with_context(|| format!("{} not opened", path.display()))?;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Some(Self { _file: file })),
                Err(TryLockError::WouldBlock) if steps::stopped() => return Ok(None),
                Err(TryLockError::WouldBlock) => thread::sleep(TICK),
                Err(TryLockError::Error(error)) => {
                    return Err(error).with_context(|| format!("{} not locked", path.display()));
                }
            }
        }
    }
}
