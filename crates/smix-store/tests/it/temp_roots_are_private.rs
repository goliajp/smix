//! Tests that run at once and ask for a root by the same name each get
//! their own directory.

use crate::temp_root::temp_root;

#[test]
fn two_roots_asked_for_by_one_name_are_two_directories() {
    let first = temp_root("same");
    std::fs::write(first.path().join("kept"), b"1").expect("write");
    let second = temp_root("same");
    assert_ne!(
        first.path(),
        second.path(),
        "two roots asked for by one name got one directory"
    );
    assert!(
        first.path().join("kept").exists(),
        "making the second root removed what the first held"
    );
}
