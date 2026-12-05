use crate::{Store, StoreError, prefix};

impl Store {
    /// Registered simulators.
    #[must_use]
    pub fn sims(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::SIMS,
        }
    }

    /// A project's default device — its path keyed to an alias string.
    /// The value is a pointer into `sims`, not a device fact.
    #[must_use]
    pub fn project_devices(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::PROJECT_DEVICES,
        }
    }

    /// Runner processes.
    #[must_use]
    pub fn runners(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::RUNNERS,
        }
    }

    /// Flow attempt records.
    #[must_use]
    pub fn attempts(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::ATTEMPTS,
        }
    }

    /// The whole store as JSON, for a human looking for the problem.
    ///
    /// Values that parse as JSON appear as JSON; values that do not
    /// appear as a hex string. A dump is what you run when something is
    /// already wrong, so one unreadable value must not be what stops
    /// you seeing the other forty.
    pub fn dump_json(&self) -> Result<String, StoreError> {
        let mut map = serde_json::Map::new();
        for key in self.raw_keys() {
            let raw = self
                .inner
                .get(key.as_bytes())
                .map_err(|source| StoreError::Op {
                    op: "dump",
                    key: key.clone(),
                    source: std::io::Error::other(source),
                })?;
            let value = match raw {
                None => serde_json::Value::Null,
                Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                    serde_json::Value::String(
                        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                    )
                }),
            };
            map.insert(key, value);
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(map)).map_err(|e| {
            StoreError::Corrupt {
                key: "<dump>".to_string(),
                expected: "serializable dump",
                detail: e.to_string(),
            }
        })
    }

    /// Capsule records, one per device.
    ///
    /// Per-udid, unlike the runner record: two simulators under one
    /// workspace each hold their own capsule, and always have.
    #[must_use]
    pub fn capsules(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::CAPSULES,
        }
    }

    /// Live-stream session records, one per device.
    #[must_use]
    pub fn sessions(&self) -> Namespace<'_> {
        Namespace {
            store: self,
            prefix: prefix::SESSIONS,
        }
    }

    /// A set of strings.
    ///
    /// Membership, not records: "which sims are capturing right now" is
    /// a question about the set, and asking a [`Namespace`] would mean
    /// storing a value per member that nobody reads.
    ///
    /// Reached through here rather than by handing callers the kevy
    /// handle: one crate opens kevy, and that stays true.
    #[must_use]
    pub fn set(&self, name: &'static str) -> Set<'_> {
        Set { store: self, name }
    }

    /// A value there is exactly one of.
    ///
    /// The subprocess ring is a capped list read and written in full;
    /// the reset-app-data counters are a single pair. Neither is a
    /// record among others, and putting them in a [`Namespace`] would
    /// leave a fake id in `list()` for a caller to iterate.
    ///
    /// Trimming a capped list stays with the caller — the store has no
    /// business knowing whose list is capped at what.
    #[must_use]
    pub fn singleton(&self, name: &'static str) -> Singleton<'_> {
        Singleton { store: self, name }
    }

    /// Every key in the store, prefixes included. The schema test reads
    /// this to hold the on-disk contract still.
    #[must_use]
    pub fn raw_keys(&self) -> Vec<String> {
        self.inner
            .collect_keys(None, None)
            .into_iter()
            .map(|k| String::from_utf8_lossy(&k).into_owned())
            .collect()
    }
}

/// One kind of thing the store remembers, behind its key prefix.
///
/// Callers never spell a prefix themselves — a key built at the call
/// site is a key that drifts from the one the reader uses.
pub struct Namespace<'a> {
    store: &'a Store,
    prefix: &'static str,
}

impl Namespace<'_> {
    fn full(&self, id: &str) -> String {
        format!("{}{id}", self.prefix)
    }

    /// Read one record. `None` means never written — a value that
    /// exists but cannot be read is [`StoreError::Corrupt`], not
    /// silence.
    pub fn get(&self, id: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let key = self.full(id);
        self.store
            .inner
            .get(key.as_bytes())
            .map_err(|source| StoreError::Op {
                op: "get",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Write one record, replacing any previous value.
    pub fn put(&self, id: &str, value: &[u8]) -> Result<(), StoreError> {
        let key = self.full(id);
        self.store
            .inner
            .set(key.as_bytes(), value)
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "put",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Remove one record. Removing what is not there succeeds.
    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        let key = self.full(id);
        self.store
            .inner
            .del(&[key.as_bytes()])
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "delete",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Read one record and parse it.
    ///
    /// Three outcomes, kept distinct on purpose:
    /// `Ok(None)` — never written.
    /// `Err(Corrupt)` — bytes are there but are not the expected shape.
    /// `Ok(Some(v))` — the value.
    ///
    /// Folding the middle case into the first is what turns corruption
    /// into "nothing here", and the next write erases the evidence.
    pub fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        id: &str,
    ) -> Result<Option<T>, StoreError> {
        let Some(bytes) = self.get(id)? else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| StoreError::Corrupt {
                key: self.full(id),
                expected: "JSON",
                detail: e.to_string(),
            })
    }

    /// Serialize and write one record.
    pub fn put_json<T: serde::Serialize>(&self, id: &str, value: &T) -> Result<(), StoreError> {
        let bytes = serde_json::to_vec(value).map_err(|e| StoreError::Corrupt {
            key: self.full(id),
            expected: "serializable value",
            detail: e.to_string(),
        })?;
        self.put(id, &bytes)
    }

    /// Every id in this namespace, prefix stripped.
    #[must_use]
    pub fn list(&self) -> Vec<String> {
        let pattern = format!("{}*", self.prefix);
        self.store
            .inner
            .collect_keys(Some(pattern.as_bytes()), None)
            .into_iter()
            .filter_map(|k| {
                let s = String::from_utf8_lossy(&k).into_owned();
                s.strip_prefix(self.prefix).map(str::to_string)
            })
            .collect()
    }
}

/// A value the store holds exactly one of.
pub struct Singleton<'a> {
    store: &'a Store,
    name: &'static str,
}

impl Singleton<'_> {
    fn key(&self) -> String {
        format!("{}{}", prefix::SINGLETON, self.name)
    }

    /// Read and parse it. `Ok(None)` means never written; bytes that do
    /// not parse are [`StoreError::Corrupt`], never silence.
    pub fn get_json<T: serde::de::DeserializeOwned>(&self) -> Result<Option<T>, StoreError> {
        let key = self.key();
        let raw = self
            .store
            .inner
            .get(key.as_bytes())
            .map_err(|source| StoreError::Op {
                op: "get",
                key: key.clone(),
                source: std::io::Error::other(source),
            })?;
        let Some(bytes) = raw else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| StoreError::Corrupt {
                key,
                expected: "JSON",
                detail: e.to_string(),
            })
    }

    /// Replace it.
    pub fn put_json<T: serde::Serialize>(&self, value: &T) -> Result<(), StoreError> {
        let key = self.key();
        let bytes = serde_json::to_vec(value).map_err(|e| StoreError::Corrupt {
            key: key.clone(),
            expected: "serializable value",
            detail: e.to_string(),
        })?;
        self.store
            .inner
            .set(key.as_bytes(), &bytes)
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "put",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Remove it. Removing what is not there succeeds.
    pub fn delete(&self) -> Result<(), StoreError> {
        let key = self.key();
        self.store
            .inner
            .del(&[key.as_bytes()])
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "delete",
                key,
                source: std::io::Error::other(source),
            })
    }
}

/// A set of strings in the store.
pub struct Set<'a> {
    store: &'a Store,
    name: &'static str,
}

impl Set<'_> {
    fn key(&self) -> String {
        format!("{}{}", prefix::SETS, self.name)
    }

    /// Add a member. Adding one twice leaves one.
    pub fn add(&self, member: &str) -> Result<(), StoreError> {
        let key = self.key();
        self.store
            .inner
            .sadd(key.as_bytes(), &[member.as_bytes()])
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "sadd",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Remove a member. Removing an absent one succeeds.
    pub fn remove(&self, member: &str) -> Result<(), StoreError> {
        let key = self.key();
        self.store
            .inner
            .srem(key.as_bytes(), &[member.as_bytes()])
            .map(|_| ())
            .map_err(|source| StoreError::Op {
                op: "srem",
                key,
                source: std::io::Error::other(source),
            })
    }

    /// Every member. Unordered — a set has no order, and a caller that
    /// depends on one is depending on an accident.
    pub fn members(&self) -> Result<Vec<String>, StoreError> {
        let key = self.key();
        let raw = self
            .store
            .inner
            .smembers(key.as_bytes())
            .map_err(|source| StoreError::Op {
                op: "smembers",
                key,
                source: std::io::Error::other(source),
            })?;
        Ok(raw
            .into_iter()
            .map(|m| String::from_utf8_lossy(&m).into_owned())
            .collect())
    }
}
