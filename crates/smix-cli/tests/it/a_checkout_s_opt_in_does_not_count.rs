//! An opt-in to destructive actions counts where this machine records it.
//! The old book of a checkout neither gives one nor is what a grant or a
//! revoke is read back from, and the refusals say which book stood in the way.

use super::a_destructive_opt_in_is_taken_back::{PHONE, allow, host, listed, removals, revoke};
use super::a_device_change_is_read_back::{APP, Host, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use serde_json::json;

/// The old book of the directory the commands run in: `(alias, allowed)`
/// for the one phone.
pub(super) fn old_book(host: &Host, rows: &[(&str, bool)]) {
    old_book_at(host.dir.path(), rows);
}

pub(super) fn old_book_at(checkout: &std::path::Path, rows: &[(&str, bool)]) {
    let rows: serde_json::Map<String, serde_json::Value> = rows
        .iter()
        .map(|(alias, allowed)| {
            let row = json!({
                "udid": PHONE, "kind": "physicalAndroid", "deviceName": alias,
                "destructiveOptIn": allowed, "runtime": "", "deviceType": "",
            });
            (alias.to_string(), row)
        })
        .collect();
    let smix = checkout.join(".smix");
    std::fs::create_dir_all(&smix).expect("the temp dir is writable");
    std::fs::write(smix.join("sims.json"), json!({ "sims": rows }).to_string())
        .expect("the book is written");
}

/// What `sim uninstall` said on `device`, refused before any tool was asked.
pub(super) fn refused(host: &Host, device: &str) -> String {
    let before = removals(host);
    let out = host.run(&["sim", "uninstall", "--device", device, "--app", APP]);
    assert_eq!(removals(host), before, "{}", text(&out));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    text(&out)
}

/// Whether `sim uninstall` on `device` reached the tool.
pub(super) fn reaches(host: &Host, device: &str) -> bool {
    let before = removals(host);
    host.run(&["sim", "uninstall", "--device", device, "--app", APP]);
    removals(host) > before
}

pub(super) fn names(said: &str, parts: &[&str]) {
    for part in parts {
        assert!(said.contains(part), "`{part}` is not in: {said}");
    }
}

#[test]
fn a_phone_only_a_checkout_allows_is_refused_until_it_is_allowed_here() {
    let host = host("old-book-only", &[]);
    old_book(&host, &[("old", true)]);
    let steps = [
        "smix lease migrate",
        "smix sim allow-destructive",
        "sims.json",
    ];
    names(&refused(&host, "old"), &steps);
    assert_eq!(listed(&host), [("old".to_string(), json!(false))]);

    for verb in ["allow-destructive", "revoke-destructive"] {
        let out = host.run(&["sim", verb, "--device", "old", "--json"]);
        assert_eq!(out.status.code(), Some(1), "{verb}: {}", text(&out));
        let said = object(&out, verb);
        assert_eq!(said["cause"], "flow", "{said}");
        let message = said["message"].as_str().expect("a message");
        let steps = ["sims.json", "smix lease migrate", "smix sim register old"];
        names(message, &steps);
        assert!(!message.contains("unknown device"), "{message}");
    }

    let out = host.run(&["lease", "migrate"]);
    assert!(out.status.success(), "{}", text(&out));
    refused(&host, "old");
    allow(&host, "old");
    assert!(reaches(&host, "old"));
}

#[test]
fn a_forgotten_phone_is_not_reopened_by_a_checkout() {
    let host = host(
        "old-book-forgotten",
        &[("phone", PHONE, "physical-android")],
    );
    old_book(&host, &[("old", true)]);
    let out = host.run(&["sim", "unregister", "phone"]);
    assert!(out.status.success(), "{}", text(&out));
    refused(&host, "old");
}

#[test]
fn a_machine_registry_that_cannot_be_read_is_why_a_checkout_s_phone_is_refused() {
    let host = host("old-book-unread", &[("phone", PHONE, "physical-android")]);
    old_book(&host, &[("old", true)]);
    let devices = host.machine.join("devices");
    let store = smix_store::Store::open(&devices).expect("opens");
    store.sims().put("broken", b"not json").expect("puts");
    store.sync().expect("syncs");
    drop(store);
    let before = removals(&host);
    let out = host.run(&[
        "sim",
        "uninstall",
        "--device",
        "old",
        "--app",
        APP,
        "--json",
    ]);
    assert_eq!(removals(&host), before, "{}", text(&out));
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let answer = object(&out, "sim uninstall");
    assert_eq!(answer["cause"], "host", "{answer}");
    names(
        &answer.to_string(),
        &["device registry", "could not be read"],
    );
}

#[test]
fn a_checkout_alias_changes_the_machine_s_device_with_that_identifier() {
    let other = "FAKESMXOTHER02";
    let host = host(
        "checkout-exact-id",
        &[
            ("phone", PHONE, "physical-android"),
            (PHONE, other, "physical-android"),
        ],
    );
    old_book(&host, &[("old", true)]);
    allow(&host, "old");
    let read = || {
        smix_simctl::registry::MergedRegistry::of_machine(&host.machine.join("devices"))
            .expect("machine registry")
    };
    use smix_simctl::registry::Consent;
    assert!(matches!(read().consent_for_id(PHONE), Consent::Allowed(_)));
    assert!(!matches!(read().consent_for_id(other), Consent::Allowed(_)));
    revoke(&host, "old");
    assert!(!matches!(read().consent_for_id(PHONE), Consent::Allowed(_)));
}

#[test]
fn a_name_on_which_the_books_disagree_cannot_grant() {
    let other = "FAKESMXOTHER02";
    let host = host(
        "checkout-disagrees",
        &[("conflict", other, "physical-android")],
    );
    old_book(&host, &[("conflict", true)]);
    let out = host.run(&["sim", "allow-destructive", "--device", "conflict"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let view = smix_simctl::registry::MergedRegistry::of_machine(&host.machine.join("devices"))
        .expect("machine registry");
    assert!(!matches!(
        view.consent_for_id(other),
        smix_simctl::registry::Consent::Allowed(_)
    ));
}

/// `old` is a name only the checkout has, for a phone this machine holds.
#[test]
fn a_checkout_s_name_grants_and_revokes_on_the_machine_s_rows() {
    for recorded in [false, true] {
        let tag = format!("old-book-name-{recorded}");
        let host = host(&tag, &[("phone", PHONE, "physical-android")]);
        old_book(&host, &[("old", recorded)]);
        refused(&host, "old");

        let said = allow(&host, "old");
        read_back(&said, Ok(()));
        assert_eq!(said["after"]["alias"], "phone", "{said}");
        for name in ["old", "phone"] {
            assert!(reaches(&host, name), "{name} once allowed");
        }

        let said = revoke(&host, "old");
        read_back(&said, Ok(()));
        assert_eq!(said["before"]["destructiveAllowed"], true, "{said}");
        for name in ["old", "phone"] {
            refused(&host, name);
        }
    }
}

/// A word that is a checkout's alias for one phone and the device name of
/// another on this machine goes to the one every other command takes.
#[test]
fn a_checkout_s_alias_comes_before_a_device_name_of_the_machine_s() {
    let host = host("old-book-word", &[]);
    let iphone = "00000000-00000000002E70CF";
    for (alias, id, kind, name) in [
        ("handset", PHONE, "physical-android", "the handset"),
        ("tablet", iphone, "physical-ios", "old"),
    ] {
        let register = ["sim", "register", alias, "--device", id, "--kind", kind];
        let out = host.run(&[&register[..], &["--name", name]].concat());
        assert!(out.status.success(), "{}", text(&out));
    }
    old_book(&host, &[("old", false)]);
    let said = allow(&host, "old");
    assert_eq!(said["device"]["id"], PHONE, "{said}");
}

/// The checkout's `phone` withholds what the machine allows. The grant is
/// read back from the machine's registry, and says what stops it here. What
/// it says to do ends with the phone allowed in the checkout, and the
/// checkout keeps what else it has.
#[test]
fn what_a_refusing_book_s_refusal_says_to_do_opens_the_phone_there() {
    for kind in ["sims.json", "store"] {
        let host = host(
            &format!("old-book-stops-{kind}"),
            &[("phone", PHONE, "physical-android")],
        );
        old_book(&host, &[("phone", false)]);
        let smix = host.dir.path().join(".smix");
        let file = smix.join("sims.json");
        std::fs::write(smix.join("config.yaml"), "# kept\n").expect("writes");
        if kind == "store" {
            // an older smix folded the file into a store and left the file
            let store = smix_store::Store::open(&smix).expect("opens");
            smix_store::import_legacy_records(&store.sims(), &file, "sims").expect("imports");
            store.sync().expect("syncs");
            drop(store);
        }
        let said = allow(&host, "phone");
        read_back(&said, Ok(()));
        assert_eq!(said["after"]["destructiveAllowed"], true, "{said}");
        let again = text(&host.run(&["sim", "allow-destructive", "--device", "phone"]));
        names(
            &again,
            &["already allowed", ".smix", "still refused on phone here"],
        );
        let said = refused(&host, "phone");
        names(&said, &[".smix", "machine's registry allows"]);
        assert!(!said.contains("smix lease migrate"), "{said}");

        let discovered = host
            .dir
            .path()
            .canonicalize()
            .expect("the checkout is there")
            .join(".smix/sims.json");
        let in_file = format!("take phone out of {}", discovered.display());
        names(&said, &[&in_file]);
        if kind == "store" {
            // both books are named, and the file is edited before the store
            // is opened again: opening it takes the file's rows in
            names(
                &said,
                &["SMIX_SIMS_JSON='", "first imports any legacy registry"],
            );
            assert!(
                said.find(&in_file) < said.find("SMIX_SIMS_JSON='"),
                "{said}"
            );
            old_book(&host, &[]);
            let command = said
                .lines()
                .find_map(|l| l.trim().strip_prefix("SMIX_SIMS_JSON='"))
                .expect("the command to run");
            let (book, args) = command.split_once("' smix ").expect("a path and a command");
            let args: Vec<&str> = args.split(' ').collect();
            let out = host.command(&args).env("SMIX_SIMS_JSON", book).output();
            let out = out.expect("smix runs");
            assert!(out.status.success(), "{}", text(&out));
        } else {
            assert!(!said.contains("SMIX_SIMS_JSON"), "{said}");
            old_book(&host, &[]);
        }
        assert!(reaches(&host, "phone"), "{kind}");
        let kept = std::fs::read_to_string(smix.join("config.yaml"));
        assert_eq!(kept.expect("reads"), "# kept\n");
    }
}

/// A book may call anything an emulator or a simulator. This machine holds
/// neither of these, so it is for the platform to say, and it lists one.
#[test]
fn a_device_only_a_book_calls_virtual_is_one_when_the_platform_lists_it() {
    const SIMULATOR: &str = "11111111-2222-3333-4444-5555000002E7";
    const ATTACHED: &str = "11111111-2222-3333-4444-5555000002E8";
    let host = host("old-book-virtual", &[]);
    let listed = json!({ "devices": { "com.apple.CoreSimulator.SimRuntime.iOS-27-0": [{
        "udid": SIMULATOR, "name": "made up", "state": "Booted", "isAvailable": true,
        "deviceTypeIdentifier": "com.apple.CoreSimulator.SimDeviceType.iPhone-17",
    }] } });
    host.xcrun(&format!("*list*) echo '{listed}'; exit 0;;"));
    let row = |id: &str, kind: &str| {
        json!({
            "udid": id, "kind": kind, "deviceName": id, "destructiveOptIn": true,
            "runtime": "", "deviceType": "",
        })
    };
    let rows = json!({ "sims": {
        "simulated": row(SIMULATOR, "simulator"),
        "a-phone": row(ATTACHED, "simulator"),
        "another": row(PHONE, "emulator"),
    } });
    let smix = host.dir.path().join(".smix");
    std::fs::create_dir_all(&smix).expect("the temp dir is writable");
    std::fs::write(smix.join("sims.json"), rows.to_string()).expect("writes");
    for name in ["simulated", SIMULATOR] {
        assert!(reaches(&host, name), "{name}");
    }
    for name in ["a-phone", ATTACHED, "another", PHONE] {
        let said = refused(&host, name);
        names(
            &said,
            &["not a device smix may address", "smix sim register"],
        );
    }
}

/// No registry has either. The platform lists the simulator, and nothing
/// vouches for the serial.
#[test]
fn an_unregistered_simulator_goes_on_and_an_unregistered_serial_does_not() {
    const SIMULATOR: &str = "11111111-2222-3333-4444-5555000002E9";
    let host = host("unregistered", &[]);
    let listed = json!({ "devices": { "com.apple.CoreSimulator.SimRuntime.iOS-27-0": [{
        "udid": SIMULATOR, "name": "made up", "state": "Booted", "isAvailable": true,
        "deviceTypeIdentifier": "com.apple.CoreSimulator.SimDeviceType.iPhone-17",
    }] } });
    host.xcrun(&format!("*list*) echo '{listed}'; exit 0;;"));
    assert!(reaches(&host, SIMULATOR));
    names(&refused(&host, PHONE), &[PHONE, "smix sim register"]);
}
