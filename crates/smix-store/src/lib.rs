//! The one place smix persists anything.
//!
//! Before this, persistence was three unrelated things: a valkey set
//! and a postgres table in `smix-server`, and hand-written JSON files
//! for everything the CLI remembers. The JSON half wrote through
//! `let _ = std::fs::write(...)` — a failed write was indistinguishable
//! from a successful one, and two `smix` processes could truncate each
//! other's registry.
//!
//! One store, one set of failure semantics, one way to look inside.
//!
//! # Which kevy
//!
//! `kevy-embedded` from crates.io, at whatever version `Cargo.toml` pins —
//! never the sibling checkout, because code written against a local path
//! dependency does not compile for anyone else. Which version that is does
//! not belong here: this paragraph named 3.18 across five bumps after it
//! stopped being true, and a comment cannot be the second place a fact
//! lives without eventually being the wrong one.
//!
//! What is worth stating is what the embed cannot reach. kevy's storage
//! work lands server-first: 5.4's packed row is a `[server]` config key,
//! and the embedded facade neither exposes it nor names the `kevy-store`
//! setter behind it, so a row here keeps the general representation
//! whatever the server's default becomes. It would take a declared table
//! as well, and this crate declares none.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use kevy_embedded::Store as KevyStore;
mod kv;
mod lock;
pub mod telemetry;
pub use kv::{Namespace, Set, Singleton};
use lock::kevy_config;

mod engine;
mod import;
pub use import::{import_legacy_records, import_legacy_records_as};

/// Key prefixes. One namespace per kind of thing smix remembers.
///
/// These strings are the on-disk contract: renaming one orphans every
/// record a user already has, so `schema.rs` asserts their exact shape
/// and a rename has to go through a test.
mod prefix {
    /// Registered simulators, keyed by UDID.
    pub const SIMS: &str = "sim:";
    /// Runner processes, keyed by device.
    pub const RUNNERS: &str = "runner:";
    /// Flow attempt records, keyed by flow identity.
    pub const ATTEMPTS: &str = "attempt:";
    /// Values that exist once: read whole, written whole.
    pub const SINGLETON: &str = "one:";
    /// Capsule records, keyed by device UDID.
    pub const CAPSULES: &str = "capsule:";
    /// Sets — membership, not records.
    pub const SETS: &str = "set:";
    /// Live-stream session records, keyed by device UDID.
    pub const SESSIONS: &str = "session:";
    /// A project's default device: the alias a project resolves to when
    /// no --device is given, keyed by the project's path. The value is
    /// the alias string only — a pointer into the sims namespace, never a
    /// device fact (no UDID / kind / opt-in lives here).
    pub const PROJECT_DEVICES: &str = "project-device:";
}

/// What can go wrong touching the store.
///
/// Every variant names the key or path involved. A bare `io::Error`
/// reaching a flow author says "something failed" and nothing else.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The store could not be opened at this path.
    #[error("smix store at {path} could not be opened: {source}")]
    Open {
        /// The directory smix tried to persist into.
        path: PathBuf,
        /// The underlying failure.
        ///
        /// Deliberately `io::Error` and not kevy 4's `KevyError`, even
        /// though the engine now returns its own type. This variant also
        /// carries smix's own filesystem failures — the lock file, the
        /// directory — and making them wear an engine error would be a
        /// lie about where they came from. Nothing in or out of this
        /// workspace matches on the cause, so the structure would buy
        /// nothing while breaking this crate's published API; the
        /// engine's message text survives the conversion intact.
        #[source]
        source: std::io::Error,
    },
    /// A read or write against a key failed.
    #[error("smix store: {op} on `{key}` failed: {source}")]
    Op {
        /// The operation attempted (`get`, `put`, `delete`, `list`).
        op: &'static str,
        /// The full key, prefix included.
        key: String,
        /// The underlying failure. See `Open` for why this is
        /// `io::Error` rather than the engine's own type.
        #[source]
        source: std::io::Error,
    },
    /// A stored value could not be understood.
    ///
    /// Deliberately not `None`: a value that exists but cannot be
    /// parsed is a different situation from a key that was never
    /// written, and collapsing the two is how corruption gets read as
    /// absence.
    #[error("smix store: the value at `{key}` is not valid {expected}: {detail}")]
    Corrupt {
        /// The key whose value could not be read.
        key: String,
        /// What the caller expected to find.
        expected: &'static str,
        /// Why it could not be read.
        detail: String,
    },
}

/// smix's persistent state.
///
/// # One process at a time
///
/// `kevy-embedded` is an in-process store: it assumes whoever opened
/// the directory owns it, and it takes no cross-process lock. smix
/// breaks that assumption routinely — a flow runs for minutes while
/// someone registers a simulator in another terminal — and two
/// instances appending to one AOF lose each other's writes. Measured,
/// not assumed: a concurrent-register test failed two runs in five
/// before this lock existed.
///
/// So opening the store takes an exclusive advisory lock on the root
/// and holds it until the `Store` is dropped. Callers open for an
/// operation and drop; a `Store` kept alive for the length of a flow
/// would block every other smix command on that directory.
///
/// `Debug` prints the root, never the contents: a store may hold a
/// user's device registry, and a panic message is not where that
/// belongs.
pub struct Store {
    inner: KevyStore,
    root: PathBuf,
    /// Held for the lifetime of the store. Dropping the file releases
    /// the lock, and the kernel does it too if this process dies —
    /// which a lockfile of our own would not.
    _lock: std::fs::File,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").field("root", &self.root).finish()
    }
}

impl Store {
    /// Where this store persists. Useful in errors and diagnostics.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether a smix built against kevy 3 could still open this store.
    ///
    /// `Some(true)`: the log is still in the old record format, so going
    /// back is an install. `Some(false)`: a rewrite has upgraded it, and
    /// going back now needs a keyspace export through a client. `None`:
    /// there is no log to ask about — which is not the same as "no way
    /// back", and a caller that collapses the two reports a loss that
    /// never happened.
    ///
    /// Forwarded rather than reimplemented: this crate is the one place
    /// smix touches the engine, and the engine is what knows.
    #[must_use]
    pub fn downgradeable_to_kevy3(&self) -> Option<bool> {
        self.inner.downgradeable_to_v3()
    }

    /// Force the append-only log to disk.
    ///
    /// Writes already go to the AOF; this is for the moments smix wants
    /// them durable *now* — before spawning a runner that may outlive
    /// this process, or before exiting.
    ///
    /// **Not `flush`.** kevy's `Store::flush` is `FLUSHALL`: it empties
    /// the store. The name collides with `Write::flush`, which is what
    /// it looks like it should be, and the deprecation notice on it
    /// caught this method calling it while its own doc comment claimed
    /// to be pushing writes to disk. Nothing here calls `flush` or
    /// `flushall`; smix has no reason to erase a user's state.
    pub fn sync(&self) -> Result<(), StoreError> {
        self.inner.fsync_aof().map_err(|source| StoreError::Op {
            op: "sync",
            key: "<aof>".to_string(),
            source: std::io::Error::other(source),
        })
    }
}
