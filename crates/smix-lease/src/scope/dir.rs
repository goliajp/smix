//! Where scopes are stored, and changing one under its lock.

use super::{Scope, ScopeError};
use crate::store::machine_root;
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};

/// Where a machine's scopes live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDir(PathBuf);

impl ScopeDir {
    /// This machine's, `None` when it has no home for one.
    #[must_use]
    pub fn machine() -> Option<Self> {
        machine_root().map(|r| Self(r.join("scopes")))
    }

    /// A directory named outright, for a test.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self(path.into())
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// [`Self::update`] for a scope that has been declared: one that covers
    /// no device is an error naming those that do, and is not created. A
    /// misspelt name would otherwise be a scope that protects nothing.
    pub fn update_declared<T>(
        &self,
        name: &str,
        f: impl FnOnce(&mut Scope) -> T,
    ) -> Result<T, ScopeError> {
        valid_name(name)?;
        let undeclared = || ScopeError::Undeclared {
            name: name.to_string(),
            others: self.names().map_err(Box::new),
        };
        if !self.file(name).exists() {
            return Err(undeclared());
        }
        self.update(name, |s| (!s.devices.is_empty()).then(|| f(s)))?
            .ok_or_else(undeclared)
    }

    /// Delete a scope nobody holds or waits for. `Ok(Err(scope))` is one
    /// somebody does, left as it was.
    pub fn remove(
        &self,
        name: &str,
        now: DateTime<Utc>,
        alive: &super::Alive<'_>,
    ) -> Result<Result<(), Scope>, ScopeError> {
        valid_name(name)?;
        let path = self.file(name);
        if !path.exists() {
            return Err(ScopeError::Absent {
                name: name.to_string(),
            });
        }
        // under the scope's lock, so nobody takes it between the look and
        // the delete; the lock file stays, since deleting it would give
        // two processes two different locks
        self.locked(name, || {
            let mut s = self.read(name)?;
            s.settle(now, alive).map_err(|why| ScopeError::Unsettled {
                path: path.clone(),
                why,
            })?;
            if s.holder.is_some() || !s.queue.is_empty() {
                return Ok(Err(s));
            }
            std::fs::remove_file(&path).map_err(ScopeError::io(&path))?;
            Ok(Ok(()))
        })
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.json"))
    }

    /// Every scope's name, sorted; none when the directory does not exist.
    pub fn names(&self) -> Result<Vec<String>, ScopeError> {
        let entries = match std::fs::read_dir(&self.0) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(ScopeError::io(&self.0)(e)),
        };
        let mut names = Vec::new();
        for e in entries {
            let p = e.map_err(ScopeError::io(&self.0))?.path();
            if p.extension().is_some_and(|x| x == "json")
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    /// Read `name`, let `f` change it, and write it back, all under the
    /// scope's lock so two processes never interleave.
    pub fn update<T>(&self, name: &str, f: impl FnOnce(&mut Scope) -> T) -> Result<T, ScopeError> {
        self.locked(name, || {
            let mut scope = self.read(name)?;
            let before = scope.clone();
            let out = f(&mut scope);
            if scope != before {
                let path = self.file(name);
                let tmp = self.0.join(format!(".{name}.{}.tmp", std::process::id()));
                let json = serde_json::to_vec_pretty(&scope).map_err(ScopeError::Unwritable)?;
                std::fs::write(&tmp, json).map_err(ScopeError::io(&tmp))?;
                std::fs::rename(&tmp, &path).map_err(ScopeError::io(&path))?;
            }
            Ok(out)
        })
    }

    fn locked<T>(
        &self,
        name: &str,
        f: impl FnOnce() -> Result<T, ScopeError>,
    ) -> Result<T, ScopeError> {
        valid_name(name)?;
        std::fs::create_dir_all(&self.0).map_err(ScopeError::io(&self.0))?;
        let lock_path = self.0.join(format!(".{name}.lock"));
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(ScopeError::io(&lock_path))?;
        lock.lock().map_err(ScopeError::io(&lock_path))?;
        f()
    }

    /// Read `name` without its lock. A write replaces the file whole, so
    /// this sees one version or the next, never half of one.
    pub fn peek(&self, name: &str) -> Result<Scope, ScopeError> {
        valid_name(name)?;
        self.read(name)
    }

    fn read(&self, name: &str) -> Result<Scope, ScopeError> {
        let path = self.file(name);
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| ScopeError::Malformed { path, error }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Scope::default()),
            Err(e) => Err(ScopeError::io(path)(e)),
        }
    }
}

/// A scope name is a file name here, so it is kept to what is safe in one.
pub fn valid_name(name: &str) -> Result<(), ScopeError> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.');
    if ok {
        Ok(())
    } else {
        Err(ScopeError::BadName {
            name: name.to_string(),
        })
    }
}
