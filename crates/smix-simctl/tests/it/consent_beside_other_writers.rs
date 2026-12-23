//! Consent is decided and written while the registry is held, so a command
//! that writes at the same time is not undone by what was read before it.

use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};
use std::path::Path;
use std::sync::Barrier;
use std::time::Duration;

const PHONE: &str = "FAKEBESIDE01";
const OTHER: &str = "FAKEBESIDE02";
const ROUNDS: usize = 60;

fn phone(udid: &str) -> RegisteredSim {
    RegisteredSim {
        device_name: "a phone".into(),
        kind: DeviceKind::PhysicalAndroid,
        destructive_opt_in: Default::default(),
        udid: udid.into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: None,
        locale: None,
        runner_port: None,
    }
}

/// Run both at once.
fn together(one: impl FnOnce() + Send, other: impl FnOnce() + Send) {
    let start = Barrier::new(2);
    std::thread::scope(|s| {
        s.spawn(|| {
            start.wait();
            one();
        });
        start.wait();
        other();
    });
}

fn register(path: &Path, alias: &str, row: RegisteredSim) {
    SimRegistry::register(path, alias, row).expect("registers");
}

/// The checkout's store is held, so a migration that has begun is waiting to
/// read it when the revoke is made.
#[test]
fn a_migration_under_way_does_not_undo_a_revoke() {
    let root = tempfile::tempdir().expect("temp root");
    let machine = root.path().join("machine");
    let checkout = root.path().join("checkout");
    for (book, alias) in [(&machine, "phone"), (&checkout, "old")] {
        register(book, alias, phone(PHONE));
        SimRegistry::allow_destructive(book, alias).expect("grants");
    }

    let held = smix_store::Store::open(&checkout).expect("opens");
    std::thread::scope(|s| {
        let migration = s.spawn(|| SimRegistry::migrate(&machine, std::slice::from_ref(&checkout)));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!migration.is_finished(), "it did not wait for the checkout");
        SimRegistry::revoke_destructive(&machine, "phone").expect("revokes");
        drop(held);
        migration.join().expect("no panic").expect("migrates");
    });
    let after = SimRegistry::load(&machine).expect("loads");
    assert_eq!(after.sims().len(), 2);
    super::phone_books::all(
        &super::phone_books::outside(&machine),
        &["old", "phone", PHONE],
        false,
    );
}

/// Either order ends with the alias gone.
#[test]
fn a_grant_or_a_revoke_does_not_bring_back_a_forgotten_alias() {
    for had in [false, true] {
        for round in 0..ROUNDS {
            let root = tempfile::tempdir().expect("temp root");
            let path = root.path().join("machine");
            register(&path, "phone", phone(PHONE));
            if had {
                SimRegistry::allow_destructive(&path, "phone").expect("grants");
            }
            register(&path, "kept", phone(OTHER));
            together(
                || {
                    // refused when the alias is gone first
                    let _ = if had {
                        SimRegistry::revoke_destructive(&path, "phone").map(|_| ())
                    } else {
                        SimRegistry::allow_destructive(&path, "phone").map(|_| ())
                    };
                },
                || {
                    SimRegistry::unregister(&path, "phone").expect("forgets");
                },
            );
            let after = SimRegistry::load(&path).expect("loads");
            let left: Vec<&String> = after.sims().keys().collect();
            assert_eq!(left, ["kept"], "round {round}, revoke: {had}");
        }
    }
}

/// `phone` is given to another device while the opt-in of the first is
/// taken back: either order leaves it naming the other.
#[test]
fn a_revoke_does_not_undo_a_registration() {
    for round in 0..ROUNDS {
        let root = tempfile::tempdir().expect("temp root");
        let path = root.path().join("machine");
        register(&path, "phone", phone(PHONE));
        SimRegistry::allow_destructive(&path, "phone").expect("grants");
        together(
            || {
                let _ = SimRegistry::revoke_destructive(&path, "phone");
            },
            || register(&path, "phone", phone(OTHER)),
        );
        let after = SimRegistry::load(&path).expect("loads");
        assert_eq!(after.sims()["phone"].udid, OTHER, "round {round}");
    }
}
