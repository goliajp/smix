//! Opening a store only if it is there creates nothing.

use crate::temp_root::temp_root;
use smix_store::Store;

#[test]
fn a_store_that_is_not_there_is_none_and_stays_absent() {
    let tmp = temp_root("open-existing");
    let root = tmp.path().join("gone");
    assert!(Store::open_existing(&root).unwrap().is_none());
    assert!(!root.exists(), "open_existing created {}", root.display());
}

#[test]
fn a_store_that_is_there_is_opened() {
    let tmp = temp_root("open-existing-there");
    drop(Store::open(tmp.path()).unwrap());
    assert!(Store::open_existing(tmp.path()).unwrap().is_some());
}
