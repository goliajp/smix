use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Enough history to diagnose a batch or two while keeping the dump
/// snapshot cheap to serialize.
const MAX_PERSISTED_FLOWS: usize = 32;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedAttempt {
    pub attempt_index: u32,
    pub status: String,
    pub error_class: Option<String>,
    pub ips_generated: Option<String>,
    pub wall_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedFlow {
    pub flow_name: String,
    pub attempts: Vec<PersistedAttempt>,
    /// `serde(default)` is load-bearing: the blob written before
    /// this field existed has no such key, and without a default the
    /// merge in [`snapshot`] would call that history corrupt —
    /// losing it to the very change that exists to keep it.
    #[serde(default)]
    pub recorded_at_ms: u64,
}

fn persist_cell() -> &'static Mutex<Option<PathBuf>> {
    static INSTANCE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(None))
}

pub fn set_persist_path(path: PathBuf) {
    let mut g = match persist_cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    *g = Some(path);
}

fn persist_path_copy() -> Option<PathBuf> {
    let g = match persist_cell().lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    g.clone()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Blocking, not best-effort. Waiting a few milliseconds behind a
/// neighbour is the price of the record existing at all.
fn open() -> Option<smix_store::Store> {
    let path = persist_path_copy()?;
    match smix_store::Store::open(&super::diag_store::root_of(&path)) {
        Ok(store) => Some(store),
        Err(e) => {
            eprintln!("smix: flow-attempts: {e}");
            None
        }
    }
}

pub fn record(flow_name: &str, attempts: &[PersistedAttempt]) {
    let Some(store) = open() else {
        return;
    };
    let flow = PersistedFlow {
        flow_name: flow_name.to_string(),
        attempts: attempts.to_vec(),
        recorded_at_ms: now_ms(),
    };
    if let Err(e) = store.attempts().put_json(flow_name, &flow) {
        eprintln!("smix: persist flow-attempts: {e}");
        return;
    }
    trim(&store);
    if let Err(e) = store.sync() {
        eprintln!("smix: persist flow-attempts: {e}");
    }
}

/// Under the lock [`record`] already holds. Opening the store again
/// here would be a second read-modify-write window — the shape this
/// module exists to no longer have.
fn trim(store: &smix_store::Store) {
    let ns = store.attempts();
    let mut dated: Vec<(u64, String)> = Vec::new();
    for id in ns.list() {
        match ns.get_json::<PersistedFlow>(&id) {
            Ok(Some(flow)) => dated.push((flow.recorded_at_ms, id)),
            Ok(None) => {}
            // Unreadable is not a candidate for eviction: deleting it
            // erases the evidence of whatever wrote it.
            Err(e) => eprintln!("smix: read flow-attempts {id}: {e}"),
        }
    }
    let Some(excess) = dated.len().checked_sub(MAX_PERSISTED_FLOWS) else {
        return;
    };
    if excess == 0 {
        return;
    }
    dated.sort();
    for (_, id) in dated.into_iter().take(excess) {
        if let Err(e) = ns.delete(&id) {
            eprintln!("smix: trim flow-attempts {id}: {e}");
        }
    }
}

pub fn snapshot() -> Vec<PersistedFlow> {
    let Some(store) = open() else {
        return Vec::new();
    };
    let mut by_name: BTreeMap<String, PersistedFlow> = BTreeMap::new();
    // The blob this used to be: read, never rewritten. Migrating it
    // would mean writing a whole blob again, which is the thing that
    // lost records in the first place.
    match store
        .singleton("flow-attempts")
        .get_json::<Vec<PersistedFlow>>()
    {
        Ok(Some(old)) => {
            for flow in old {
                by_name.insert(flow.flow_name.clone(), flow);
            }
        }
        Ok(None) => {}
        Err(e) => eprintln!("smix: read flow-attempts: {e}"),
    }
    let ns = store.attempts();
    for id in ns.list() {
        match ns.get_json::<PersistedFlow>(&id) {
            Ok(Some(flow)) => {
                by_name.insert(flow.flow_name.clone(), flow);
            }
            Ok(None) => {}
            Err(e) => eprintln!("smix: read flow-attempts {id}: {e}"),
        }
    }
    let mut flows: Vec<PersistedFlow> = by_name.into_values().collect();
    flows.sort_by(|a, b| {
        a.recorded_at_ms
            .cmp(&b.recorded_at_ms)
            .then_with(|| a.flow_name.cmp(&b.flow_name))
    });
    flows
}
