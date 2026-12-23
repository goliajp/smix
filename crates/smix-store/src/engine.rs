use std::path::Path;

use kevy_embedded::Store as KevyStore;

use crate::{StoreError, kevy_config};

/// Open the engine in `dir`, the store lock already held.
///
/// The engine claims its directory with a lock of its own, so holding
/// ours leaves one way for that claim to be taken: a child this process
/// is starting on another thread. It holds copies of both locks from
/// fork until exec closes them one at a time, and ours can come free
/// first. Waiting for the engine's lock here waits for that exec.
///
/// The wait's own lock is released by unlocking, not by closing: a child
/// started while it is held has a copy of that descriptor too, and a
/// close here would leave the lock with the child until its exec, so the
/// engine would be refused again.
///
/// One wait is enough: once it has unlocked, no descriptor in this process
/// or its children holds the engine's lock, so a second refusal is another
/// engine and is said.
pub(crate) fn open_engine(dir: &Path) -> Result<KevyStore, StoreError> {
    match KevyStore::open(kevy_config(dir)) {
        Err(kevy_embedded::KevyError::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
            std::fs::File::open(dir.join("LOCK"))
                .and_then(|f| f.lock().map(|()| f))
                .and_then(|f| f.unlock())
                .map_err(|source| StoreError::Open {
                    path: dir.join("LOCK"),
                    source,
                })?;
            opened(dir, KevyStore::open(kevy_config(dir)))
        }
        r => opened(dir, r),
    }
}

fn opened(
    dir: &Path,
    r: Result<KevyStore, kevy_embedded::KevyError>,
) -> Result<KevyStore, StoreError> {
    r.map_err(|source| StoreError::Open {
        path: dir.to_path_buf(),
        source: std::io::Error::other(source),
    })
}
