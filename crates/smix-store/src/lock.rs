use crate::engine::open_engine;
use crate::{Store, StoreError};
use kevy_embedded::{Config, KevyMetric, Store as KevyStore};
use std::path::Path;

/// Compact the AOF when it has outgrown what it holds.
///
/// kevy compacts on its own, but the trigger rides the reaper's tick,
/// and smix is a one-shot CLI: the process is gone in milliseconds and
/// that tick never comes. So the log only ever grew. Measured on a
/// working install: 100 MB of append holding 3,783 live commands —
/// 26 KB of history per surviving fact, replayed in full at the start
/// of every command, twice, forever.
///
/// The check is a `stat`, so the common case costs nothing. The
/// rewrite is synchronous and holds the store lock this process
/// already owns; at this size it is milliseconds, and it happens on
/// roughly one command in a thousand.
///
/// Failure is not fatal and not silent: an uncompacted log is slower,
/// not wrong, and a caller who cannot compact should still get their
/// answer.
fn compact_if_overgrown(store: &KevyStore, dir: &Path) {
    /// Past this, the log is mostly history. Redis' own floor is 64
    /// MiB and it compacts on a live server's timer; smix has no timer,
    /// so it compacts lower and on open.
    const COMPACT_ABOVE_BYTES: u64 = 16 * 1024 * 1024;

    let Ok(meta) = std::fs::metadata(dir.join("aof-0.aof")) else {
        return;
    };
    if meta.len() < COMPACT_ABOVE_BYTES {
        return;
    }
    match store.rewrite_aof() {
        Ok(Some(stats)) => eprintln!(
            "smix: compacted the state log — {} bytes for {} keys (was {})",
            stats.bytes,
            stats.keys,
            meta.len()
        ),
        Ok(None) => {}
        Err(e) => eprintln!(
            "smix: the state log is {} bytes and could not be compacted: {e}",
            meta.len()
        ),
    }
}

/// How smix opens the embedded store: persisted under `dir`, and quiet
/// when there is nothing to say.
///
/// kevy announces every replay of its append-only log on stderr. For a
/// server that is a boot banner; smix opens the store on every command, so
/// every command printed it, into terminals, CI logs and AI transcripts —
/// and this repository's scripts grew forty-one `grep -v '^kevy:'` filters,
/// whose exit status then stood in for smix's.
///
/// Registering a metric sink is kevy's own switch for that: the
/// informational line stops and the numbers arrive here as data. The sink
/// is registered for that effect and keeps nothing. A replay that lost
/// bytes is still said, by kevy: its `kevy WARN: … dropped a
/// non-replayable tail …` is an incident signal the switch never silences
/// (measured with a partial last write appended to the log), so saying it
/// again here would be the same event reported twice.
pub(super) fn kevy_config(dir: &Path) -> Config {
    Config::default()
        .with_persist(dir)
        .with_metric_sink(|_: KevyMetric| {})
}

/// `root` made if need be, and its lock file opened (not yet locked).
fn lock_file(root: &Path) -> Result<std::fs::File, StoreError> {
    std::fs::create_dir_all(root).map_err(|source| StoreError::Open {
        path: root.to_path_buf(),
        source,
    })?;
    let lock_path = root.join("store.lock");
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|source| StoreError::Open {
            path: lock_path,
            source,
        })
}

impl Store {
    /// Open (or create) the store under `root`.
    ///
    /// `root` is the directory smix already owns — `.smix/` for
    /// project-local state, the user data dir for cross-project state.
    /// The store lives in `root/kv`.
    pub fn open(root: &Path) -> Result<Self, StoreError> {
        let _span = smix_timing::span_with(|| format!("store open {}", root.display()));
        let lock = lock_file(root)?;
        // Blocking, not try_lock: a second smix waits its turn rather
        // than failing, which is what a user expects from two commands
        // in two terminals. `File::lock` is std's own since 1.89 — an
        // added crate for this would have been a dependency for
        // something the standard library already does.
        lock.lock().map_err(|source| StoreError::Open {
            path: root.join("store.lock"),
            source,
        })?;
        let dir = root.join("kv");
        let inner = open_engine(&dir)?;
        compact_if_overgrown(&inner, &dir);
        Ok(Store {
            inner,
            root: root.to_path_buf(),
            _lock: lock,
        })
    }

    /// Open the store only if nobody else holds it.
    ///
    /// [`Self::open`] blocks, which is right for a command the user is
    /// waiting on. It is wrong on a hot path: the subprocess ring
    /// persists after *every* `xcrun simctl` invocation, and blocking
    /// there would stall real work behind an unrelated smix process for
    /// the sake of a diagnostic record.
    ///
    /// `Ok(None)` means the store is busy. Callers who get it should do
    /// what they already do when a best-effort write fails — carry on,
    /// and let the next attempt persist.
    pub fn try_open(root: &Path) -> Result<Option<Self>, StoreError> {
        let lock = lock_file(root)?;
        if lock.try_lock().is_err() {
            return Ok(None);
        }
        let dir = root.join("kv");
        let inner = open_engine(&dir)?;
        Ok(Some(Store {
            inner,
            root: root.to_path_buf(),
            _lock: lock,
        }))
    }

    /// [`Self::open`], only if a store is already under `root`; `Ok(None)`
    /// and nothing created when there is none. For a reader, which must not
    /// leave a store behind where it looked.
    pub fn open_existing(root: &Path) -> Result<Option<Self>, StoreError> {
        if !root.join("kv").is_dir() {
            return Ok(None);
        }
        Self::open(root).map(Some)
    }
}
