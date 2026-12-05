use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Read a singleton from disk the first time someone needs it.
///
/// Loading all three at startup opened the store four times for a
/// plain `smix sim list`; each open replays the AOF and takes the
/// store's blocking lock, a chance to queue behind another smix.
///
/// The flag is only latched once a path exists. A read that happens
/// before `set_persist_path` must leave it alone: latching there
/// would mean the path, once set, is never read at all — the load
/// would be permanently skipped rather than merely deferred.
pub(super) fn ensure_loaded(
    flag: &'static OnceLock<Mutex<bool>>,
    persist: &'static Mutex<Option<PathBuf>>,
    load: fn(),
) {
    let mut done = match flag.get_or_init(|| Mutex::new(false)).lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if *done {
        return;
    }
    let has_path = match persist.lock() {
        Ok(g) => g.is_some(),
        Err(poisoned) => poisoned.into_inner().is_some(),
    };
    if !has_path {
        return;
    }
    load();
    *done = true;
}

/// Resolve a caller-supplied path to the store root.
///
/// Callers pass what used to be a JSON file path. Keeping their
/// signatures means the CLI wiring in `main.rs` does not move.
pub(super) fn root_of(path: &Path) -> std::path::PathBuf {
    if path.extension().is_some_and(|e| e == "json") {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    }
}

/// Read one diagnostic singleton.
///
/// A value that will not parse is reported and treated as absent —
/// the caller has nothing better to do with it — but it is reported,
/// where before it vanished.
pub(super) fn load<T: serde::de::DeserializeOwned>(path: &Path, name: &'static str) -> Option<T> {
    let store = match smix_store::Store::open(&root_of(path)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("smix: read {name}: {e}");
            return None;
        }
    };
    match store.singleton(name).get_json::<T>() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("smix: read {name}: {e}");
            None
        }
    }
}

/// Write one diagnostic singleton, without making the caller wait.
///
/// `try_open` rather than `open`: this runs after every simctl
/// invocation, and a diagnostic must never queue behind another
/// smix process. Busy means skip — the next call persists, which is
/// what the best-effort comment here always promised.
pub(super) fn store<T: serde::Serialize>(path: &Path, name: &'static str, value: &T) {
    match smix_store::Store::try_open(&root_of(path)) {
        Ok(None) => {}
        Ok(Some(store)) => {
            if let Err(e) = store.singleton(name).put_json(value) {
                eprintln!("smix: persist {name}: {e}");
            } else if let Err(e) = store.sync() {
                eprintln!("smix: persist {name}: {e}");
            }
        }
        Err(e) => eprintln!("smix: persist {name}: {e}"),
    }
}
