//! Reading the registry writes nothing.

use super::SimRegistry;

#[test]
fn reading_a_machine_with_no_registry_creates_none() {
    let root = tempfile::tempdir().unwrap();
    let gone = root.path().join("gone").join("devices");
    let view = SimRegistry::open_books(Some(&gone), &[]);
    assert_eq!(view.registry.all().count(), 0);
    assert!(
        !root.path().join("gone").exists(),
        "reading the registry created {}",
        root.path().join("gone").display()
    );
}

#[test]
fn a_registry_that_exists_is_still_read() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("devices");
    let sim: super::RegisteredSim = serde_json::from_value(
        serde_json::json!({"udid": "U-1", "deviceName": "one", "runtime": "r", "deviceType": "t"}),
    )
    .unwrap();
    SimRegistry::register(&dir, "one", sim).unwrap();
    let view = SimRegistry::open_books(Some(&dir), &[]);
    assert_eq!(
        view.registry.all().map(|(a, _)| a).collect::<Vec<_>>(),
        ["one"]
    );
}
