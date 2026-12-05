use super::SubprocessRecord;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

fn cell() -> &'static Mutex<VecDeque<SubprocessRecord>> {
    static INSTANCE: OnceLock<Mutex<VecDeque<SubprocessRecord>>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(VecDeque::with_capacity(128)))
}

/// Persist path for the ring buffer. `None` = in-memory only. Set
/// once at process startup via [`set_persist_path`]; unchanged for
/// the lifetime of the process.
///
/// Persistence matters because supervisor cycles can kill the CLI
/// faster than a `/diagnostic/dump` can snapshot the in-memory
/// buffer, yielding empty payloads. The file survives cycles, so
/// post-mortem tools read it rather than the (now-gone) in-memory
/// state.
fn persist_cell() -> &'static Mutex<Option<PathBuf>> {
    static INSTANCE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(None))
}

/// Install a persist path. The stored value is read on first use,
/// not here — see [`super::diag_store::ensure_loaded`] for why the
/// eager version cost every command three store opens.
pub fn set_persist_path(path: PathBuf) {
    let mut g = match persist_cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    *g = Some(path);
}

fn loaded_flag() -> &'static OnceLock<Mutex<bool>> {
    static INSTANCE: OnceLock<Mutex<bool>> = OnceLock::new();
    &INSTANCE
}

fn ensure_loaded() {
    super::diag_store::ensure_loaded(loaded_flag(), persist_cell(), load_persisted);
}

fn persist_path_copy() -> Option<PathBuf> {
    let g = match persist_cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    g.clone()
}

/// Record one invocation. Ring buffer capped at 128
/// entries; oldest evicted on push. When [`super::set_subprocess_ring_persist_path`] is
/// active, atomically writes the buffer to disk after the mutation
/// so a subsequent supervisor-cycle doesn't lose the observation.
pub fn record_subprocess(entry: SubprocessRecord) {
    ensure_loaded();
    {
        let mut g = match cell().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if g.len() >= 128 {
            g.pop_front();
        }
        g.push_back(entry);
    }
    if let Some(path) = persist_path_copy() {
        let snapshot: Vec<PersistedRecord> = snapshot().into_iter().map(Into::into).collect();
        // Best-effort in the sense that matters: failure never
        // affects the caller of `xcrun simctl`. It is no longer
        // best-effort in the sense of being invisible.
        super::diag_store::store(&path, "subprocess-ring", &snapshot);
    }
}

/// Snapshot the current ring buffer. Ordered oldest → newest.
pub fn snapshot() -> Vec<SubprocessRecord> {
    ensure_loaded();
    let g = match cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    g.iter().cloned().collect()
}

/// Load a previously-persisted ring from disk. No-op
/// when the file does not exist. Called by CLI startup after
/// [`set_persist_path`] so the in-memory view starts with the
/// last-known state. Silently drops parse failures — corrupt files
/// are noise, not fatal.
pub fn load_persisted() {
    let Some(path) = persist_path_copy() else {
        return;
    };
    let Some(records) = super::diag_store::load::<Vec<PersistedRecord>>(&path, "subprocess-ring")
    else {
        return;
    };
    let mut g = match cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    for r in records.into_iter().rev().take(128).rev() {
        g.push_back(r.into_record());
    }
}

/// On-disk representation. Kept separate from
/// [`SubprocessRecord`] because the wall-clock timestamp is a
/// `SystemTime` which does not serde-derive cleanly; we convert to
/// UNIX millis for a stable JSON shape.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PersistedRecord {
    argv: Vec<String>,
    exit_code: Option<i32>,
    wall_ms: u64,
    stderr_head: String,
    timestamp_ms: u64,
}

impl From<SubprocessRecord> for PersistedRecord {
    fn from(r: SubprocessRecord) -> Self {
        let timestamp_ms = r
            .timestamp
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self {
            argv: r.argv,
            exit_code: r.exit_code,
            wall_ms: r.wall_ms,
            stderr_head: r.stderr_head,
            timestamp_ms,
        }
    }
}

impl PersistedRecord {
    fn into_record(self) -> SubprocessRecord {
        let timestamp = UNIX_EPOCH + Duration::from_millis(self.timestamp_ms);
        SubprocessRecord {
            argv: self.argv,
            exit_code: self.exit_code,
            wall_ms: self.wall_ms,
            stderr_head: self.stderr_head,
            timestamp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn persist_roundtrip_after_supervisor_cycle_simulation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("ring.json");
        set_persist_path(path.clone());

        record_subprocess(SubprocessRecord {
            argv: vec!["shutdown".into(), "UDID-A".into()],
            exit_code: Some(0),
            wall_ms: 42,
            stderr_head: String::new(),
            timestamp: SystemTime::now(),
        });
        // The property that matters is survival across a restart,
        // not which file holds it — asserting the filename made this
        // test a check on the implementation the record moved out of.

        // Simulate supervisor cycle: clear in-memory then load.
        {
            let mut g = cell().lock().unwrap();
            g.clear();
        }

        // Asked about OUR record, not about the ring's length.
        //
        // The ring is process-global and every subprocess this
        // binary runs writes to it, so `len() == 1` and
        // `is_empty()` were claims about what every other test in
        // the process happened to be doing. They held for as long
        // as no sibling ran a subprocess; the day one did, this
        // test failed twice in three runs and named nothing that
        // had changed. What it is for -- a record survives a
        // restart -- is true regardless of who else is recording.
        let ours =
            |r: &SubprocessRecord| r.argv == vec!["shutdown".to_string(), "UDID-A".to_string()];
        assert!(
            !snapshot().iter().any(ours),
            "the clear did not take our record out of the ring"
        );

        load_persisted();
        let after = snapshot();
        let found = after
            .iter()
            .find(|r| ours(r))
            .expect("our record did not come back from the persisted ring");
        assert_eq!(found.exit_code, Some(0));
        assert_eq!(found.wall_ms, 42);
    }
}
