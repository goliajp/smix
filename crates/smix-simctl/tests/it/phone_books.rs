//! Registry books of one made-up phone, written row by row, and the answer
//! a view gives for it.

use serde_json::{Value, json};
use smix_simctl::registry::{Consent, MergedRegistry, SimRegistry};
use std::path::{Path, PathBuf};

pub const PHONE: &str = "FAKECONSENT01";
/// The device name every row of it has.
pub const NAME: &str = "a handset";

/// A row as an older smix wrote it, whatever this one would record.
pub fn row(udid: &str, kind: &str, allowed: bool) -> Value {
    json!({
        "udid": udid, "kind": kind, "deviceName": NAME,
        "runtime": "", "deviceType": "", "destructiveOptIn": allowed,
    })
}

pub fn phone(allowed: bool) -> Value {
    row(PHONE, "physicalAndroid", allowed)
}

/// A store under `root` with these rows in it.
pub fn book(root: &Path, name: &str, rows: &[(&str, Value)]) -> PathBuf {
    let path = root.join(name);
    std::fs::create_dir_all(&path).expect("the temp dir is writable");
    let store = smix_store::Store::open(&path).expect("opens");
    for (alias, row) in rows {
        store.sims().put_json(alias, row).expect("puts");
    }
    store.sync().expect("syncs");
    path
}

/// A `sims.json` in `dir` with these rows in it.
pub fn file(dir: &Path, rows: &[(&str, Value)]) -> PathBuf {
    std::fs::create_dir_all(dir).expect("the temp dir is writable");
    let rows: serde_json::Map<String, Value> = rows
        .iter()
        .map(|(alias, row)| (alias.to_string(), row.clone()))
        .collect();
    let at = dir.join("sims.json");
    std::fs::write(&at, json!({ "sims": rows }).to_string()).expect("the file is written");
    at
}

/// The registration a command makes: it never carries an opt-in.
pub fn register(path: &Path, alias: &str, udid: &str) {
    let row = serde_json::from_value(row(udid, "physicalAndroid", false)).expect("a row");
    SimRegistry::register(path, alias, row).expect("registers");
}

/// What a command run outside every checkout reads.
pub fn outside(machine: &Path) -> MergedRegistry {
    SimRegistry::open_books(Some(machine), &[])
}

/// What a command run in the checkout of `book` reads.
pub fn inside(machine: &Path, book: &Path) -> MergedRegistry {
    SimRegistry::open_books(Some(machine), &[book.to_path_buf()])
}

pub fn allowed(view: &MergedRegistry, name: &str) -> bool {
    matches!(view.consent(name), Consent::Allowed(_))
}

/// Why `name` is refused.
pub fn why(view: &MergedRegistry, name: &str) -> String {
    match view.consent(name) {
        Consent::Refused(why) => why.to_string(),
        other => panic!("{name} is not refused: {other:?}"),
    }
}

/// Every name in `names`, all allowed or all refused.
pub fn all(view: &MergedRegistry, names: &[&str], want: bool) {
    assert!(!names.is_empty());
    for name in names {
        assert_eq!(allowed(view, name), want, "{name}");
    }
}
