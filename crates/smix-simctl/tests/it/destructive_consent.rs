//! Whether a phone lets a destructive action through, when it has more than
//! one name or a book that is not this machine's says something of it.

use super::phone_books::{
    NAME, PHONE, all, allowed, book, file, inside, outside, phone, register, row, why,
};
use smix_simctl::registry::{Consent, SimRegistry};
use std::path::Path;

const OTHER: &str = "FAKECONSENT02";

fn root() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp root")
}

fn grant(machine: &Path, name: &str) {
    SimRegistry::allow_destructive(machine, name).expect("grants");
}

fn revoke(machine: &Path, name: &str) {
    SimRegistry::revoke_destructive(machine, name).expect("revokes");
}

/// `smix sim erase --device phone` acts on the alias `phone`; consent asked
/// for by the same word goes to the same device, not to one whose device
/// name happens to be that word.
#[test]
fn consent_goes_to_the_device_the_word_resolves_to() {
    let root = root();
    let mut tablet = row(OTHER, "physicalAndroid", false);
    tablet["deviceName"] = "phone".into();
    let rows = [("a-tablet", tablet), ("phone", phone(false))];
    let machine = book(root.path(), "machine", &rows);
    let (alias, already) = SimRegistry::allow_destructive(&machine, "phone").expect("registered");
    assert_eq!((alias.as_str(), already), ("phone", false));
    let view = outside(&machine);
    assert!(allowed(&view, "phone") && !allowed(&view, "a-tablet"));
}

#[test]
fn a_platform_identifier_is_not_an_alias_or_another_android_serial() {
    let root = root();
    let lower = PHONE.to_ascii_lowercase();
    let rows = [
        ("phone", phone(false)),
        (PHONE, row(&lower, "physicalAndroid", false)),
    ];
    let machine = book(root.path(), "machine", &rows);
    SimRegistry::allow_destructive_by_id(&machine, PHONE).expect("grant exact device");
    let view = outside(&machine);
    assert!(matches!(view.consent_for_id(PHONE), Consent::Allowed(_)));
    assert!(!matches!(view.consent_for_id(&lower), Consent::Allowed(_)));
    assert!(
        !allowed(&view, PHONE),
        "as a reference it is the other phone"
    );
    SimRegistry::revoke_destructive_by_id(&machine, PHONE).expect("revoke exact device");
    assert!(!matches!(
        outside(&machine).consent_for_id(PHONE),
        Consent::Allowed(_)
    ));
}

/// A refusal may be read by somebody who is not the phone's owner and can
/// run what it names.
fn the_owner_is_named_first(said: &str) {
    let owner = said.find("the person who owns ");
    assert!(
        owner.is_some() && owner < said.find("smix sim allow-destructive"),
        "{said}"
    );
}

/// Rows an earlier smix left disagreeing are one refusal, whatever name
/// asks, until a grant records one answer under every name.
#[test]
fn names_that_disagree_are_refused_and_a_grant_or_a_revoke_holds_for_each() {
    let root = root();
    let names = ["first", "second", NAME, PHONE];
    for (i, by) in names.into_iter().enumerate() {
        for mixed in [[true, false], [false, true]] {
            let rows = [("first", phone(mixed[0])), ("second", phone(mixed[1]))];
            let machine = book(root.path(), &format!("machine-{i}-{}", mixed[0]), &rows);
            all(&outside(&machine), &names, false);
            let said = why(&outside(&machine), by);
            let refusing = if mixed[0] { "second" } else { "first" };
            let command = format!("smix sim allow-destructive --device {refusing}");
            assert!(
                said.contains("disagree") && said.contains(&command),
                "{said}"
            );
            the_owner_is_named_first(&said);

            grant(&machine, by);
            all(&outside(&machine), &names, true);
            revoke(&machine, by);
            all(&outside(&machine), &names, false);
        }
    }
}

/// A row for a phone already held neither opens it nor closes it.
#[test]
fn a_registration_takes_the_answer_the_phone_has() {
    let root = root();
    let machine = root.path().join("machine");
    register(&machine, "phone", PHONE);
    grant(&machine, "phone");
    register(&machine, "second", PHONE);
    all(&outside(&machine), &["phone", "second", PHONE], true);
    // the same alias again, as a change of --runner-port is made
    register(&machine, "phone", PHONE);
    all(&outside(&machine), &["phone", "second", PHONE], true);
    revoke(&machine, "second");
    register(&machine, "third", PHONE);
    all(&outside(&machine), &["phone", "second", "third"], false);
}

/// An alias moved to another phone brings nothing of the first one's.
#[test]
fn an_alias_registered_for_another_phone_takes_that_phone_s_answer() {
    let root = root();
    let machine = root.path().join("machine");
    register(&machine, "phone", PHONE);
    register(&machine, "kept", PHONE);
    grant(&machine, "phone");
    register(&machine, "phone", OTHER);
    let view = outside(&machine);
    assert!(!allowed(&view, "phone") && !allowed(&view, OTHER));
    all(&view, &["kept", PHONE], true);
    register(&machine, "phone", PHONE);
    assert!(allowed(&outside(&machine), "phone"));
}

/// A phone whose last name moved away is held no more, and comes back refused.
#[test]
fn a_phone_that_lost_its_last_name_comes_back_refused() {
    let root = root();
    let machine = root.path().join("machine");
    register(&machine, "phone", PHONE);
    grant(&machine, "phone");
    register(&machine, "phone", OTHER);
    register(&machine, "phone", PHONE);
    assert!(!allowed(&outside(&machine), "phone"));
}

/// `b` is a name only the machine has: the book refuses the phone under `a`,
/// which both have, and the phone is what it refuses.
#[test]
fn a_book_that_refuses_a_phone_stops_every_name_of_it_in_its_checkout() {
    let root = root();
    let checkout = book(root.path(), "checkout", &[("a", phone(false))]);
    let machine = book(
        root.path(),
        "machine",
        &[("a", phone(true)), ("b", phone(true))],
    );
    let names = ["a", "b", NAME, PHONE];
    all(&outside(&machine), &names, true);
    let view = inside(&machine, &checkout);
    all(&view, &names, false);
    for name in names {
        let said = why(&view, name);
        assert!(said.contains(checkout.to_str().expect("utf-8")), "{said}");
        assert!(said.contains("This machine's registry allows"), "{said}");
    }
    let rows = view.registry.sims();
    assert_eq!(rows.len(), 2, "the book's refusal is not a row's");
}

/// The stop is under a name both have. A book that has the phone under a
/// name of its own only says nothing about this machine's.
#[test]
fn a_checkout_s_own_name_for_a_phone_gets_the_machine_s_answer() {
    let root = root();
    for (i, (recorded, granted)) in [(true, false), (false, true)].into_iter().enumerate() {
        let checkout = book(root.path(), &format!("c{i}"), &[("old", phone(recorded))]);
        let machine = book(root.path(), &format!("m{i}"), &[("phone", phone(granted))]);
        all(&inside(&machine, &checkout), &["old", "phone"], granted);
        SimRegistry::migrate(&machine, &[checkout]).expect("migrates");
        all(&outside(&machine), &["old", "phone", PHONE], granted);
    }
}

/// A phone the machine holds is a phone, whatever a book calls it. The
/// book's name sorts first, so it is the row an identifier finds.
#[test]
fn a_book_that_calls_a_held_phone_something_else_does_not_open_it() {
    let root = root();
    let mut nameless = phone(true);
    nameless.as_object_mut().expect("a row").remove("kind");
    let kinds = [
        row(PHONE, "emulator", true),
        row(PHONE, "simulator", true),
        nameless,
    ];
    let mut judged = 0;
    for (i, called) in kinds.into_iter().enumerate() {
        for granted in [false, true] {
            let tag = |what: &str| format!("{what}-{i}-{granted}");
            let checkout = book(root.path(), &tag("c"), &[("a-name", called.clone())]);
            let machine = book(root.path(), &tag("m"), &[("phone", phone(granted))]);
            let view = inside(&machine, &checkout);
            all(&view, &["a-name", "phone", NAME, PHONE], granted);
            let found = view.registry.lookup(PHONE).expect("a row");
            assert!(found.kind.is_physical(), "{found:?}");

            SimRegistry::migrate(&machine, &[checkout]).expect("migrates");
            let after = outside(&machine);
            all(&after, &["a-name", "phone", PHONE], granted);
            assert!(after.registry.sims()["a-name"].kind.is_physical());
            judged += 1;
        }
    }
    assert_eq!(judged, 6);
}

/// Held by nobody here and called an emulator by a book: that book is not
/// the platform, so the answer is neither yes nor no.
#[test]
fn a_device_this_machine_does_not_hold_is_neither_allowed_nor_refused() {
    let root = root();
    let checkout = book(root.path(), "c", &[("odd", row(PHONE, "emulator", true))]);
    let machine = book(
        root.path(),
        "m",
        &[("other", row(OTHER, "physicalIos", true))],
    );
    let view = inside(&machine, &checkout);
    for name in ["odd", PHONE, "nothing-has-this-name"] {
        assert_eq!(view.consent(name), Consent::Unregistered, "{name}");
    }
    assert!(allowed(&view, "other"));
}

/// The rows that would withhold it cannot be read, so nothing says it is
/// allowed.
#[test]
fn a_machine_registry_that_does_not_load_allows_nothing() {
    let root = root();
    let checkout = book(
        root.path(),
        "checkout",
        &[("old", phone(true)), ("phone", phone(true))],
    );
    let machine = book(root.path(), "machine", &[("phone", phone(true))]);
    let store = smix_store::Store::open(&machine).expect("opens");
    store.sims().put("broken", b"not json").expect("puts");
    store.sync().expect("syncs");
    drop(store);
    assert!(SimRegistry::load(&machine).is_err());
    let view = inside(&machine, &checkout);
    all(&view, &["old", "phone", PHONE], false);
    assert!(why(&view, "old").contains("could not be read"));
    let (unread, _) = view.unread().expect("it says which");
    assert_eq!(unread, machine);
}

/// What the file beside the registry says is why, and only where nothing
/// else is: it is not taken over, and not read as an answer.
#[test]
fn a_file_beside_the_registry_gives_the_reason_and_no_opt_in() {
    let root = root();
    let machine = root.path().join("machine");
    let at = file(&machine, &[("phone", phone(true))]);
    let reason = |view| {
        let said = why(&view, "phone");
        let parts = [
            "does not count",
            "smix sim allow-destructive --device phone",
        ];
        let there = parts.iter().all(|p| said.contains(p));
        assert!(
            there && said.contains(at.to_str().expect("utf-8")),
            "{said}"
        );
        the_owner_is_named_first(&said);
    };
    reason(outside(&machine));
    grant(&machine, "phone");
    assert!(allowed(&outside(&machine), "phone"));
    revoke(&machine, "phone");
    reason(outside(&machine));

    let checkout = book(root.path(), "checkout", &[("phone", phone(false))]);
    let said = why(&inside(&machine, &checkout), "phone");
    assert!(said.contains(checkout.to_str().expect("utf-8")), "{said}");
    assert!(!said.contains("does not count"), "{said}");
}

/// Two of the file's names for one phone, and one the machine has: each
/// arrives with the answer the phone has here.
#[test]
fn a_name_from_the_file_takes_the_answer_the_phone_has() {
    let root = root();
    for granted in [false, true] {
        let at = format!("machine-{granted}");
        let machine = book(root.path(), &at, &[("phone", phone(granted))]);
        let rows = [
            ("one", phone(!granted)),
            ("two", row(PHONE, "emulator", true)),
        ];
        file(&machine, &rows);
        all(&outside(&machine), &["one", "two", "phone", PHONE], granted);
    }
}

#[test]
fn a_phone_only_an_old_book_records_is_its_owner_s_to_allow_too() {
    let why = smix_simctl::registry::Refusal::OnlyInACheckout("sims.json".into());
    the_owner_is_named_first(&why.to_string());
}
