//! The iOS runner's bundle id prefix is a setting of a registered physical
//! iPhone: recorded by `sim register`, shown where the registry is read,
//! used by `runner up` unless the flag says another, and refused by name
//! for every other kind of device and for a value that is not a prefix.

use super::a_device_change_is_read_back::{Host, done};
use super::a_scope_is_taken_in_turn::text;

const PHONE: &str = "00000000-0000000000000C11";
const ADB: &str = "devices*) echo 'List of devices attached'; exit 0;;";

fn register(host: &Host, alias: &str, id: &str, kind: &str, prefix: Option<&str>) {
    let mut line = vec!["sim", "register", alias, "--device", id, "--kind", kind];
    if let Some(prefix) = prefix {
        line.extend(["--runner-bundle-prefix", prefix]);
    }
    let said = done(host, &line);
    assert_eq!(
        said["after"].get("runnerBundlePrefix"),
        prefix.map(serde_json::Value::from).as_ref(),
        "{said}"
    );
}

fn registered_rows(host: &Host) -> Vec<serde_json::Value> {
    let out = host.run(&["sim", "list", "--registered", "--json"]);
    let said: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    said["devices"].as_array().expect("devices").clone()
}

#[test]
fn a_registered_prefix_is_shown_by_the_result_and_by_the_listing() {
    let host = Host::with_adb("prefix-registered", ADB);
    register(
        &host,
        "phone",
        PHONE,
        "physical-ios",
        Some("com.example.team"),
    );
    register(
        &host,
        "bare",
        "00000000-0000000000000C12",
        "physical-ios",
        None,
    );

    let rows = registered_rows(&host);
    assert_eq!(rows.len(), 2, "{rows:?}");
    let prefix_of = |alias: &str| {
        let row = rows.iter().find(|r| r["alias"] == alias).expect(alias);
        row.get("runnerBundlePrefix").cloned()
    };
    assert_eq!(prefix_of("phone"), Some("com.example.team".into()));
    assert_eq!(prefix_of("bare"), None);
}

#[test]
fn registering_any_other_kind_with_a_prefix_is_refused_and_writes_nothing() {
    let host = Host::with_adb("prefix-other-kinds", ADB);
    let kinds = [
        ("simulator", "00000000-0000-4000-8000-0000000000C1"),
        ("emulator", "emulator-5998"),
        ("physical-android", "MADEUPSERIAL01"),
    ];
    for (kind, id) in kinds {
        let out = host.run(&[
            "sim",
            "register",
            "made-up",
            "--device",
            id,
            "--kind",
            kind,
            "--runner-bundle-prefix",
            "com.example.team",
        ]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{kind}: {said}");
        assert!(
            said.contains("--runner-bundle-prefix applies to a physical iPhone only"),
            "{kind}: {said}"
        );
    }
    assert_eq!(registered_rows(&host), Vec::<serde_json::Value>::new());
}

#[test]
fn a_value_that_is_not_a_prefix_is_refused_before_anything_runs() {
    let host = Host::with_adb("prefix-invalid", ADB);
    let invalid = [
        "team",
        ".com.example",
        "com.example.",
        "com..example",
        "com.exa mple",
    ];
    let mut refused = 0;
    for bad in invalid {
        let lines: [Vec<&str>; 2] = [
            vec![
                "sim",
                "register",
                "phone",
                "--device",
                PHONE,
                "--kind",
                "physical-ios",
            ],
            vec!["runner", "up", "--device", PHONE],
        ];
        for mut line in lines {
            // `=`, so a value with a leading dot or a space is one argument
            let flag = format!("--runner-bundle-prefix={bad}");
            line.push(&flag);
            let out = host.run(&line);
            let said = text(&out);
            assert_eq!(out.status.code(), Some(2), "{line:?}: {said}");
            assert!(
                said.contains("is not a bundle id prefix"),
                "{line:?}: {said}"
            );
            refused += 1;
        }
    }
    assert_eq!(refused, 10);
    assert_eq!(registered_rows(&host), Vec::<serde_json::Value>::new());
}

#[test]
fn runner_up_refuses_a_prefix_for_a_device_that_is_not_a_physical_iphone() {
    let host = Host::with_adb("prefix-runner-up-refused", ADB);
    register(&host, "droid", "MADEUPSERIAL01", "physical-android", None);
    let prefix = ["--runner-bundle-prefix", "com.example.team"];

    let out = host.run(&[&["runner", "up", "--device", "droid"], &prefix[..]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("the Android runner is an APK with a fixed package name")
            && said.contains("droid is not registered as a physical iPhone"),
        "{said}"
    );

    // an id the registry does not hold is taken for a simulator
    let simulator = "00000000-0000-4000-8000-0000000000C1";
    let out = host.run(&[&["runner", "up", "--device", simulator], &prefix[..]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("a simulator's runner is built unsigned")
            && said.contains("dev.smix.SmixRunner")
            && said.contains("drop --runner-bundle-prefix"),
        "{said}"
    );
}

#[test]
fn runner_up_takes_the_flag_before_the_registered_prefix() {
    let host = Host::with_adb("prefix-precedence", ADB);
    register(
        &host,
        "phone",
        PHONE,
        "physical-ios",
        Some("com.example.recorded"),
    );
    // without --app the command stops before it builds or forwards anything
    let up = ["runner", "up", "--device", "phone", "--team", "ZZTEAM0001"];

    let out = host.run(&up);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("no --app passed"), "{said}");
    assert!(
        said.contains(
            "runner up: a runner built by this command is signed as com.example.recorded.SmixRunner and \
             com.example.recorded.SmixRunnerUITests (registered for phone)"
        ),
        "{said}"
    );

    let out = host.run(&[&up[..], &["--runner-bundle-prefix", "com.example.said"]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "runner up: a runner built by this command is signed as com.example.said.SmixRunner and \
             com.example.said.SmixRunnerUITests (--runner-bundle-prefix)"
        ),
        "{said}"
    );
    assert!(!said.contains("com.example.recorded"), "{said}");
}
