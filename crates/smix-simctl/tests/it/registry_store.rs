//! The registry lives in the store now.
//!
//! Two things have to be true at once: a user's existing
//! `.smix/sims.json` keeps resolving (the whole existing test suite in
//! `registry.rs` exercises that path unchanged), and smix stops writing
//! that file.
//!
//! The third test is the reason for the migration. `register` used to
//! read the whole file, insert one row, and write the whole file back.
//! Two processes doing that at once — `smix sim register` in one
//! terminal while a flow registers in another — keep only whichever
//! wrote last, and the other alias is gone with no error anywhere.

use smix_simctl::registry::{RegisteredSim, SimRegistry};

fn temp_root(name: &str) -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix(&format!("smix-registry-store-{name}-"))
        .tempdir()
        .expect("temp root");
    std::fs::create_dir_all(dir.path().join(".smix")).expect("temp root");
    dir
}

fn sim(name: &str) -> RegisteredSim {
    RegisteredSim {
        device_name: name.to_string(),
        udid: format!("UDID-{name}"),
        runtime: "iOS 26.5".to_string(),
        device_type: "iPhone 16 Pro".to_string(),
        avd_name: None,
        locale: None,
        runner_port: None,
        runner_bundle_prefix: None,
        kind: smix_simctl::registry::DeviceKind::Simulator,
        destructive_opt_in: false,
    }
}

#[test]
fn a_runner_bundle_prefix_survives_the_store_and_old_rows_load_without_one() {
    let root_guard = temp_root("bundle-prefix");
    let path = root_guard.path().join(".smix/sims.json");
    let with = RegisteredSim {
        kind: smix_simctl::registry::DeviceKind::PhysicalIos,
        runner_bundle_prefix: Some("com.example.team".to_string()),
        ..sim("phone")
    };
    SimRegistry::register(&path, "phone", with).expect("register");
    SimRegistry::register(&path, "plain", sim("plain")).expect("register");

    let registry = SimRegistry::load(&path).expect("loads");
    let phone = registry.lookup("phone").expect("phone");
    assert_eq!(
        phone.runner_bundle_prefix.as_deref(),
        Some("com.example.team")
    );
    assert_eq!(
        registry
            .lookup("plain")
            .expect("plain")
            .runner_bundle_prefix,
        None
    );
    assert_eq!(
        serde_json::to_value(phone).unwrap()["runnerBundlePrefix"],
        "com.example.team"
    );

    // a row written before the field existed
    let old: RegisteredSim = serde_json::from_str(
        r#"{"deviceName":"iPhone SE","udid":"LEGACY-UDID","runtime":"","deviceType":""}"#,
    )
    .expect("an old row loads");
    assert_eq!(old.runner_bundle_prefix, None);
    // and a row without one is written without the key
    let written = serde_json::to_value(sim("plain")).unwrap();
    assert!(written.get("runnerBundlePrefix").is_none(), "{written}");
}

#[test]
fn a_row_that_carries_a_runner_bundle_prefix_loads_and_is_written_as_a_row_without_one() {
    let bare = r#"{"deviceName":"iPhone","kind":"physicalIos","udid":"00008999-000A11C0FFEE007E","runtime":"","deviceType":""}"#;
    let carrying = bare.replacen('{', r#"{"runnerBundlePrefix":"com.example.team","#, 1);
    assert_ne!(carrying, bare);
    let written = |raw: &str| {
        let row: RegisteredSim = serde_json::from_str(raw).expect("the row loads");
        serde_json::to_string(&row).expect("the row is written")
    };
    assert_eq!(
        written(&carrying),
        written(bare),
        "the registry writes a key a smix before the prefix never wrote"
    );

    // and through the store: two rows in, two rows out, neither with the key
    let root_guard = temp_root("no-prefix-key");
    let path = root_guard.path().join(".smix/sims.json");
    for (alias, raw) in [("phone", carrying.as_str()), ("plain", bare)] {
        let row: RegisteredSim = serde_json::from_str(raw).expect("the row loads");
        SimRegistry::register(&path, alias, row).expect("register");
    }
    let registry = SimRegistry::load(&path).expect("loads");
    let rows: Vec<String> = registry
        .all()
        .map(|(_, row)| serde_json::to_string(row).expect("the row is written"))
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], rows[1]);
}

const LEGACY: &str = r#"{"version":1,"sims":{"legacy-alias":{"deviceName":"iPhone SE","udid":"LEGACY-UDID","runtime":"iOS 26.5","deviceType":"iPhone SE"}}}"#;

#[test]
fn a_legacy_file_still_resolves_through_the_real_call_chain() {
    let root_guard = temp_root("legacy");
    let root = root_guard.path();
    let legacy = root.join(".smix/sims.json");
    std::fs::write(&legacy, LEGACY).expect("write legacy");

    let registry = SimRegistry::load(&legacy).expect("loads");
    let udid = registry.resolve("legacy-alias").expect("resolves");
    assert_eq!(udid, "LEGACY-UDID");
}

#[test]
fn registering_does_not_write_the_legacy_file() {
    let root_guard = temp_root("no-write");
    let root = root_guard.path();
    let legacy = root.join(".smix/sims.json");
    std::fs::write(&legacy, LEGACY).expect("write legacy");
    let before = std::fs::read_to_string(&legacy).expect("read");

    SimRegistry::register(&legacy, "fresh", sim("fresh")).expect("registers");

    assert_eq!(
        std::fs::read_to_string(&legacy).expect("read"),
        before,
        "smix still writes sims.json — the store is not the source of truth"
    );
    let registry = SimRegistry::load(&legacy).expect("loads");
    assert!(
        registry.resolve("fresh").is_ok(),
        "the new alias must be in the store"
    );
    assert!(
        registry.resolve("legacy-alias").is_ok(),
        "the imported alias must survive a later register"
    );
}

#[test]
fn two_concurrent_registers_both_survive() {
    // The read-modify-write this replaces loses one of these, silently.
    let root_guard = temp_root("concurrent");
    let root = root_guard.path();
    let legacy = root.join(".smix/sims.json");

    let a = {
        let p = legacy.clone();
        std::thread::spawn(move || SimRegistry::register(&p, "alpha", sim("alpha")))
    };
    let b = {
        let p = legacy.clone();
        std::thread::spawn(move || SimRegistry::register(&p, "beta", sim("beta")))
    };
    a.join().expect("thread a").expect("registers alpha");
    b.join().expect("thread b").expect("registers beta");

    let registry = SimRegistry::load(&legacy).expect("loads");
    assert!(registry.resolve("alpha").is_ok(), "alpha was lost");
    assert!(registry.resolve("beta").is_ok(), "beta was lost");
}

#[test]
fn a_smix_directory_works_as_well_as_a_sims_json_path() {
    // Callers pass either: the documented SMIX_SIMS_JSON points at a
    // file, while discovery yields a directory.
    let root_guard = temp_root("either");
    let root = root_guard.path();
    SimRegistry::register(&root.join(".smix"), "dir-form", sim("dir-form")).expect("registers");
    let registry = SimRegistry::load(&root.join(".smix/sims.json")).expect("loads via file path");
    assert!(registry.resolve("dir-form").is_ok());
}

#[test]
fn project_alias_round_trips_and_is_per_project() {
    let root_guard = temp_root("project-alias");
    let root = root_guard.path();
    let p = root;
    SimRegistry::set_project_alias(p, "/Users/dev/app-one", "app-one").expect("set one");
    SimRegistry::set_project_alias(p, "/Users/dev/app-two", "app-two").expect("set two");
    assert_eq!(
        SimRegistry::project_alias(p, "/Users/dev/app-one").expect("get one"),
        Some("app-one".to_string())
    );
    assert_eq!(
        SimRegistry::project_alias(p, "/Users/dev/app-two").expect("get two"),
        Some("app-two".to_string())
    );
    assert_eq!(
        SimRegistry::project_alias(p, "/Users/dev/absent").expect("get none"),
        None
    );
    // same key overwrites to the latest
    SimRegistry::set_project_alias(p, "/Users/dev/app-one", "app-one-b").expect("reset");
    assert_eq!(
        SimRegistry::project_alias(p, "/Users/dev/app-one").expect("get one again"),
        Some("app-one-b".to_string())
    );
}

/// Opting a device into destructive actions names a registered device or
/// fails: an alias nobody registered is refused by name, and nothing is
/// written for it, so a typo cannot turn into a device that has opted in.
#[test]
fn opting_in_a_device_nobody_registered_is_refused() {
    let root_guard = temp_root("opt-in-unknown");
    let root = root_guard.path();
    let path = root.join(".smix/sims.json");
    SimRegistry::register(&path, "known", sim("known")).expect("registers");

    let refused = SimRegistry::allow_destructive(&path, "never-registered");
    assert!(
        matches!(
            &refused,
            Err(smix_simctl::registry::RegistryError::UnknownDevice { device_ref, known })
                if device_ref == "never-registered" && known.contains(&"known".to_string())
        ),
        "expected UnknownDevice naming the known aliases, got {refused:?}"
    );
    let after = SimRegistry::load(&path).expect("loads");
    assert_eq!(after.sims().len(), 1, "a refused opt-in wrote a row");
    assert!(!after.sims()["known"].destructive_opt_in);
}
