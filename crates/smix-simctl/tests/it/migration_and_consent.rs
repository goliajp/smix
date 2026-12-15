//! A migration brings names, never an opt-in, and changes nothing this
//! machine said of a phone.

use super::phone_books::{PHONE, all, allowed, book, file, inside, outside, phone, register, row};
use serde_json::Value;
use smix_simctl::registry::{BookRow, MigrationReport, SimRegistry};
use std::path::{Path, PathBuf};

fn left(rows: &[BookRow]) -> Vec<(&str, &str, &Path)> {
    rows.iter()
        .map(|r| (r.alias.as_str(), r.udid.as_str(), r.book.as_path()))
        .collect()
}

/// What a dry run and the migration after it report; the two agree.
fn migrate(machine: &Path, books: &[PathBuf]) -> MigrationReport {
    let before = outside(machine).registry.sims().len();
    let told = SimRegistry::migrate_dry_run(machine, books).expect("reads");
    assert_eq!(outside(machine).registry.sims().len(), before);
    let did = SimRegistry::migrate(machine, books).expect("migrates");
    assert_eq!(format!("{told:?}"), format!("{did:?}"));
    did
}

/// The order that opened a phone again: revoked, forgotten, and brought
/// back by a book that allows.
#[test]
fn a_migration_does_not_reopen_a_phone_that_was_revoked_and_forgotten() {
    let root = tempfile::tempdir().expect("temp root");
    let one = book(root.path(), "one", &[("old", phone(true))]);
    let two = book(root.path(), "two", &[("older", phone(true))]);
    for (i, books) in [vec![one.clone()], vec![one.clone(), two.clone()]]
        .iter()
        .enumerate()
    {
        let machine = root.path().join(format!("machine-{i}"));
        register(&machine, "phone", PHONE);
        SimRegistry::allow_destructive(&machine, "phone").expect("grants");
        SimRegistry::revoke_destructive(&machine, "phone").expect("revokes");
        SimRegistry::unregister(&machine, "phone").expect("forgets");
        let report = migrate(&machine, books);
        let names = &["old", "older", PHONE][..];
        let names = if books.len() == 1 {
            &["old", PHONE]
        } else {
            names
        };
        all(&outside(&machine), names, false);
        let mut want = vec![("old", PHONE, one.as_path())];
        if books.len() == 2 {
            want.push(("older", PHONE, one.as_path()));
        }
        assert_eq!(left(&report.opt_ins_left), want);
        assert!(report.refusals_left.is_empty(), "{report:?}");
    }
}

/// A `sims.json` beside the registry in use brings the name back, not what
/// was allowed under it.
#[test]
fn the_file_beside_the_registry_does_not_reopen_a_phone() {
    let root = tempfile::tempdir().expect("temp root");
    let machine = root.path().join("machine");
    register(&machine, "phone", PHONE);
    file(&machine, &[("phone", phone(true))]);
    SimRegistry::allow_destructive(&machine, "phone").expect("grants");
    SimRegistry::revoke_destructive(&machine, "phone").expect("revokes");
    SimRegistry::unregister(&machine, "phone").expect("forgets");
    all(&outside(&machine), &["phone", PHONE], false);
    register(&machine, "second", PHONE);
    all(&outside(&machine), &["phone", "second", PHONE], false);
}

#[test]
fn a_file_no_store_ever_read_allows_nothing() {
    let root = tempfile::tempdir().expect("temp root");
    let machine = root.path().join("machine");
    let at = file(&machine, &[("phone", phone(true))]);
    let view = outside(&at);
    all(&view, &["phone", PHONE], false);
}

/// The machine allows and the book refuses: the machine's answer stands,
/// outside and for the names that came along, and the report says so.
#[test]
fn a_migration_changes_no_answer_of_this_machine_s() {
    let root = tempfile::tempdir().expect("temp root");
    let rows = [("old", phone(true)), ("phone", phone(false))];
    let checkout = book(root.path(), "checkout", &rows);
    let machine = book(root.path(), "machine", &[("phone", phone(true))]);
    let report = migrate(&machine, std::slice::from_ref(&checkout));
    all(&outside(&machine), &["old", "phone", PHONE], true);
    all(
        &inside(&machine, &checkout),
        &["old", "phone", PHONE],
        false,
    );
    assert_eq!(
        left(&report.refusals_left),
        [("phone", PHONE, checkout.as_path())]
    );
    assert!(report.narrowed.is_empty(), "{report:?}");
    assert!(report.opt_ins_left.is_empty(), "{report:?}");
}

/// One alias, two phones. The book's identifier sorts first, which used to
/// give it the machine's alias.
#[test]
fn an_alias_of_this_machine_s_keeps_its_phone() {
    const FIRST: &str = "AFAKEFIRST01";
    let root = tempfile::tempdir().expect("temp root");
    let rows = [("phone", row(FIRST, "physicalAndroid", true))];
    let checkout = book(root.path(), "checkout", &rows);
    for granted in [false, true] {
        let at = format!("machine-{granted}");
        let machine = book(root.path(), &at, &[("phone", phone(granted))]);
        let mut runs = 0;
        for added in [vec!["phone-afakefir".to_string()], Vec::new()] {
            let report = migrate(&machine, std::slice::from_ref(&checkout));
            assert_eq!(report.added, added);
            let view = outside(&machine);
            assert_eq!(view.registry.sims()["phone"].udid, PHONE);
            assert_eq!(allowed(&view, "phone"), granted);
            assert_eq!(view.registry.sims()["phone-afakefir"].udid, FIRST);
            assert!(!allowed(&view, "phone-afakefir"));
            assert_eq!(view.registry.sims().len(), 2);
            runs += 1;
        }
        assert_eq!(runs, 2);
    }
}

/// A migration that read the checkout's file used to leave its rows in a
/// store beside it, where a phone's would now stand as refused.
#[test]
fn a_migration_writes_nothing_into_the_checkout() {
    let root = tempfile::tempdir().expect("temp root");
    let checkout = root.path().join("checkout");
    file(&checkout, &[("phone", phone(true))]);
    let machine = root.path().join("machine");
    migrate(&machine, std::slice::from_ref(&checkout));
    let left: Vec<_> = std::fs::read_dir(&checkout)
        .expect("reads")
        .map(|e| e.expect("reads").file_name())
        .collect();
    assert_eq!(left, ["sims.json"]);
    SimRegistry::allow_destructive(&machine, "phone").expect("grants");
    all(&inside(&machine, &checkout), &["phone"], true);
}

/// Simulators and emulators are gated by nothing, and a migration folds
/// what their rows record as it always did.
#[test]
fn what_a_virtual_device_s_row_records_is_folded_as_before() {
    let root = tempfile::tempdir().expect("temp root");
    let mut judged = 0;
    for (kind, id) in [
        ("emulator", "emulator-6554"),
        ("simulator", "0A000000-0000-4000-8000-0000000005B1"),
    ] {
        let dev = |on| row(id, kind, on);
        // the machine's row, the book's alias and record, and then what each
        // alias records and what was narrowed
        type Case = (
            Option<bool>,
            &'static str,
            bool,
            &'static [(&'static str, bool)],
            bool,
        );
        let cases: [Case; 7] = [
            (None, "book", true, &[("book", true)], false),
            (Some(true), "own", false, &[("own", false)], true),
            (Some(false), "own", true, &[("own", false)], false),
            (Some(true), "own", true, &[("own", true)], false),
            (
                Some(false),
                "book",
                true,
                &[("book", false), ("own", false)],
                false,
            ),
            (
                Some(true),
                "book",
                true,
                &[("book", true), ("own", true)],
                false,
            ),
            (
                Some(true),
                "book",
                false,
                &[("book", false), ("own", true)],
                false,
            ),
        ];
        for (i, (own, alias, on, want, narrowed)) in cases.into_iter().enumerate() {
            let rows: Vec<(&str, Value)> = own.map(|on| ("own", dev(on))).into_iter().collect();
            let machine = book(root.path(), &format!("m-{kind}-{i}"), &rows);
            let checkout = book(root.path(), &format!("c-{kind}-{i}"), &[(alias, dev(on))]);
            let report = SimRegistry::migrate(&machine, &[checkout]).expect("migrates");
            let after = SimRegistry::load(&machine).expect("loads");
            let recorded =
                |row| serde_json::to_value(row).expect("a row")["destructiveOptIn"] == true;
            let after: Vec<(&str, bool)> = after.all().map(|(a, r)| (a, recorded(r))).collect();
            assert_eq!(after, want, "{kind} {i}");
            assert_eq!(
                !report.narrowed.is_empty(),
                narrowed,
                "{kind} {i}: {report:?}"
            );
            judged += 1;
        }
    }
    assert_eq!(judged, 14);
}
