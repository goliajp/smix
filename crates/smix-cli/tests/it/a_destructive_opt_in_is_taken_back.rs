//! `sim revoke-destructive` takes back what `sim allow-destructive`
//! granted: from then on no alias of the device lets a destructive action
//! through, and the registered-device listing says so.
//!
//! An opt-in used to stay for good. The phones are made up, the registry is
//! a machine directory of the test's own, and what a verb reaches is a
//! stand-in that writes down its arguments.

use super::a_device_change_is_read_back::{APP, Host, done, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use serde_json::{Value, json};
use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};

pub(super) const PHONE: &str = "FAKEREVOKE01";
const IPHONE: &str = "00000000-00000000002E70CE";
const SIMULATOR: &str = "11111111-2222-3333-4444-5555000002E7";
const REFUSED: &str = "is a physical device and destructive actions are not allowed on it";

pub(super) fn host(tag: &str, rows: &[(&str, &str, &str)]) -> Host {
    let host = Host::with_adb(
        tag,
        &format!(
            "devices*) echo 'List of devices attached'; printf '{PHONE}\\tdevice\\n'; exit 0;;"
        ),
    );
    host.xcrun("*devicectl*uninstall*) echo '{}'; exit 0;;");
    for (alias, id, kind) in rows {
        let out = host.run(&["sim", "register", alias, "--device", id, "--kind", kind]);
        assert!(out.status.success(), "register {alias}: {}", text(&out));
    }
    host
}

/// How many times a stand-in tool was asked to take an app off a device.
pub(super) fn removals(host: &Host) -> usize {
    let asked = host.asked().into_iter().chain(host.asked_xcrun());
    asked.filter(|call| call.contains("uninstall")).count()
}

/// Whether the gate let `sim uninstall` on `device` through to the tool.
fn uninstall_goes_through(host: &Host, device: &str) -> bool {
    let before = removals(host);
    let out = host.run(&["sim", "uninstall", "--device", device, "--app", APP]);
    let reached = removals(host) > before;
    if !reached {
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        assert!(text(&out).contains(REFUSED), "{}", text(&out));
    }
    reached
}

pub(super) fn allow(host: &Host, device: &str) -> Value {
    done(host, &["sim", "allow-destructive", "--device", device])
}

pub(super) fn revoke(host: &Host, device: &str) -> Value {
    done(host, &["sim", "revoke-destructive", "--device", device])
}

fn state(alias: &str, allowed: bool) -> Value {
    json!({ "alias": alias, "destructiveAllowed": allowed })
}

/// Each registered alias and its `destructiveOptIn`.
pub(super) fn listed(host: &Host) -> Vec<(String, Value)> {
    let out = host.run(&["sim", "list", "--registered", "--json"]);
    let said = object(&out, "sim list --registered");
    let rows = said["devices"].as_array().expect("the rows are a list");
    rows.iter()
        .map(|r| {
            let alias = r["alias"].as_str().expect("a row has an alias");
            (alias.to_string(), r["destructiveOptIn"].clone())
        })
        .collect()
}

#[test]
fn a_revoked_phone_refuses_what_it_had_allowed() {
    let phones = [
        ("made-up-android", PHONE, "physical-android"),
        ("made-up-iphone", IPHONE, "physical-ios"),
    ];
    let host = host("revoke-one", &phones);
    let mut judged = 0;
    for (alias, id, kind) in phones {
        assert!(!uninstall_goes_through(&host, alias), "{alias} at first");
        allow(&host, alias);
        assert!(uninstall_goes_through(&host, alias), "{alias} once allowed");

        let said = revoke(&host, alias);
        read_back(&said, Ok(()));
        assert_eq!(said["device"], json!({ "id": id, "kind": kind }), "{said}");
        assert_eq!(said["before"], state(alias, true), "{said}");
        assert_eq!(said["after"], state(alias, false), "{said}");
        assert!(
            !uninstall_goes_through(&host, alias),
            "{alias} once revoked"
        );
        judged += 1;
    }
    assert_eq!(judged, 2);
}

#[test]
fn a_revoke_by_one_alias_holds_for_every_alias_of_the_device() {
    let host = host(
        "revoke-aliases",
        &[
            ("first-name", PHONE, "physical-android"),
            ("other-phone", IPHONE, "physical-ios"),
            ("second-name", PHONE, "physical-android"),
        ],
    );
    for alias in ["first-name", "other-phone", "second-name"] {
        allow(&host, alias);
    }
    for name in ["first-name", "second-name", PHONE] {
        assert!(uninstall_goes_through(&host, name), "{name} once allowed");
    }

    let said = revoke(&host, "second-name");
    read_back(&said, Ok(()));
    assert_eq!(said["before"], state("second-name", true), "{said}");
    for name in ["first-name", "second-name", PHONE] {
        assert!(!uninstall_goes_through(&host, name), "{name} once revoked");
    }
    let want = [
        ("first-name", false),
        ("other-phone", true),
        ("second-name", false),
    ];
    assert_eq!(
        listed(&host),
        want.map(|(alias, allowed)| (alias.to_string(), json!(allowed)))
    );
}

/// The opt-in sits on the other alias: what is reported as read before is
/// the device's, not the named row's.
#[test]
fn a_revoke_says_the_device_was_allowed_under_another_alias() {
    let host = host(
        "revoke-other-alias",
        &[
            ("first-name", PHONE, "physical-android"),
            ("second-name", PHONE, "physical-android"),
        ],
    );
    allow(&host, "second-name");
    let said = revoke(&host, "first-name");
    read_back(&said, Ok(()));
    assert_eq!(said["before"], state("first-name", true), "{said}");
    assert_eq!(said["after"], state("first-name", false), "{said}");
    assert!(!uninstall_goes_through(&host, "second-name"));
}

#[test]
fn a_revoke_with_nothing_to_take_back_succeeds() {
    let host = host("revoke-twice", &[("made-up", PHONE, "physical-android")]);
    let never_granted = revoke(&host, "made-up");
    allow(&host, "made-up");
    let first = revoke(&host, "made-up");
    let second = revoke(&host, "made-up");
    for (said, before) in [(never_granted, false), (first, true), (second, false)] {
        read_back(&said, Ok(()));
        assert_eq!(said["before"], state("made-up", before), "{said}");
        assert_eq!(said["after"], state("made-up", false), "{said}");
    }
    let text_of = |args: &[&str]| text(&host.run(args));
    let again = text_of(&["sim", "revoke-destructive", "--device", "made-up"]);
    assert!(again.contains("were not allowed"), "{again}");
}

#[test]
fn a_device_nobody_registered_is_refused_as_the_grant_refuses_it() {
    let host = host("revoke-unknown", &[("known", PHONE, "physical-android")]);
    let [granted, revoked] = ["allow-destructive", "revoke-destructive"].map(|verb| {
        let out = host.run(&["sim", verb, "--device", "made-up", "--json"]);
        assert_eq!(out.status.code(), Some(1), "{verb}: {}", text(&out));
        object(&out, verb)
    });
    assert_eq!(revoked["cause"], "flow", "{revoked}");
    assert_eq!(revoked["message"], granted["message"], "{revoked}");
    let message = revoked["message"]
        .as_str()
        .expect("a failure has a message");
    assert!(message.contains("made-up"), "{message}");
}

/// The grant takes a simulator, which nothing gates; so does the revoke.
#[test]
fn a_simulator_is_taken_as_the_grant_takes_it() {
    let host = host("revoke-simulator", &[]);
    let row = RegisteredSim {
        device_name: "made-up-sim".into(),
        kind: DeviceKind::Simulator,
        destructive_opt_in: Default::default(),
        udid: SIMULATOR.into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: None,
        locale: None,
        runner_port: None,
    };
    SimRegistry::register(&host.machine.join("devices"), "made-up-sim", row)
        .expect("the registry is writable");
    let granted = allow(&host, "made-up-sim");
    let revoked = revoke(&host, "made-up-sim");
    read_back(&revoked, Ok(()));
    assert_eq!(revoked["device"], granted["device"], "{revoked}");
    assert_eq!(revoked["before"], state("made-up-sim", true), "{revoked}");
    assert_eq!(revoked["after"], state("made-up-sim", false), "{revoked}");
}

/// A row of the text listing, by its alias.
fn row(listing: &str, alias: &str) -> String {
    let found = listing.lines().find(|l| l.starts_with(alias));
    found
        .unwrap_or_else(|| panic!("no row for {alias}: {listing}"))
        .to_string()
}

#[test]
fn the_registered_list_says_which_phone_allows_destruction() {
    let host = host(
        "revoke-listed",
        &[
            ("asked-phone", PHONE, "physical-android"),
            ("quiet-phone", IPHONE, "physical-ios"),
        ],
    );
    let emulator = RegisteredSim {
        device_name: "made-up-avd".into(),
        kind: DeviceKind::Emulator,
        destructive_opt_in: Default::default(),
        udid: "emulator-6554".into(),
        runtime: String::new(),
        device_type: String::new(),
        avd_name: Some("made-up-avd".into()),
        locale: None,
        runner_port: None,
    };
    SimRegistry::register(&host.machine.join("devices"), "virtual", emulator)
        .expect("the registry is writable");
    let text_listing = || text(&host.run(&["sim", "list", "--registered"]));
    allow(&host, "asked-phone");

    let shown = text_listing();
    let heading = shown.lines().next().expect("a heading");
    assert!(heading.ends_with(" DESTRUCTIVE"), "{shown}");
    assert!(row(&shown, "asked-phone").ends_with(" allowed"), "{shown}");
    assert!(row(&shown, "quiet-phone").ends_with(" refused"), "{shown}");
    assert!(row(&shown, "virtual").ends_with(" machine"), "{shown}");
    assert_eq!(listed(&host)[0], ("asked-phone".into(), json!(true)));
    assert_eq!(listed(&host)[1], ("quiet-phone".into(), json!(false)));

    revoke(&host, "asked-phone");
    let shown = text_listing();
    assert!(row(&shown, "asked-phone").ends_with(" refused"), "{shown}");
    assert_eq!(listed(&host)[0], ("asked-phone".into(), json!(false)));
}

/// A file size limit of nothing keeps the store from being written,
/// whoever runs the test; it opens its log for writing before it reads.
#[test]
fn a_revoke_that_cannot_write_the_registry_does_not_say_it_is_done() {
    let host = host(
        "revoke-unwritten",
        &[("made-up", PHONE, "physical-android")],
    );
    allow(&host, "made-up");
    let revoking = ["sim", "revoke-destructive", "--device", "made-up", "--json"];
    let smix = host.command(&revoking);
    let mut limited = std::process::Command::new("/bin/sh");
    limited
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$@\"", "sh"])
        .arg(smix.get_program())
        .args(smix.get_args())
        .current_dir(host.dir.path());
    for (name, value) in smix.get_envs() {
        match value {
            Some(value) => limited.env(name, value),
            None => limited.env_remove(name),
        };
    }
    let out = limited.output().expect("sh runs");
    let said = object(&out, "sim revoke-destructive");
    assert_ne!(said["verified"], true, "{said}");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().expect("a failure has a message");
    assert!(message.contains("could not be opened"), "{message}");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(listed(&host), [("made-up".to_string(), json!(true))]);
    assert!(uninstall_goes_through(&host, "made-up"));
}
