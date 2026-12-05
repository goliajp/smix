use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

fn cell() -> &'static Mutex<Counters> {
    static INSTANCE: OnceLock<Mutex<Counters>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(Counters::default()))
}
fn persist_cell() -> &'static Mutex<Option<PathBuf>> {
    static INSTANCE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(None))
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Counters {
    pub reset_app_data_total: u64,
    pub reset_app_data_timed_out: u64,
}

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

pub fn load_persisted() {
    let Some(path) = persist_path_copy() else {
        return;
    };
    let Some(loaded) = super::diag_store::load::<Counters>(&path, "reset-app-data-counters") else {
        return;
    };
    let mut g = match cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    *g = loaded;
}

pub fn increment_total() {
    ensure_loaded();
    {
        let mut g = match cell().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.reset_app_data_total = g.reset_app_data_total.saturating_add(1);
    }
    persist_best_effort();
}

pub fn increment_timed_out() {
    ensure_loaded();
    {
        let mut g = match cell().lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        g.reset_app_data_timed_out = g.reset_app_data_timed_out.saturating_add(1);
    }
    persist_best_effort();
}

pub fn snapshot() -> Counters {
    ensure_loaded();
    let g = match cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    *g
}

fn persist_best_effort() {
    let Some(path) = persist_path_copy() else {
        return;
    };
    let snapshot = snapshot();
    super::diag_store::store(&path, "reset-app-data-counters", &snapshot);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increment_and_persist_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("counters.json");
        set_persist_path(path.clone());
        // Reset in-memory to avoid cross-test pollution.
        {
            let mut g = cell().lock().unwrap();
            *g = Counters::default();
        }
        increment_total();
        increment_total();
        increment_timed_out();
        // Read it back the way a restarted process would, rather
        // than by opening a file whose path is no longer the
        // contract.
        {
            let mut g = cell().lock().unwrap();
            *g = Counters::default();
        }
        load_persisted();
        let loaded = snapshot();
        assert_eq!(loaded.reset_app_data_total, 2);
        assert_eq!(loaded.reset_app_data_timed_out, 1);
    }
}
