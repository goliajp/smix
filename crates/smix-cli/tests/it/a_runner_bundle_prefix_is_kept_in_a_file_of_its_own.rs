//! A physical iPhone's runner bundle id prefix is kept in a file of its
//! own under the machine directory, `runner-bundle-prefix/<device id>`:
//! the registry row is written as it was before the setting existed, so a
//! smix that has never heard of the prefix still reads every row.

use super::a_device_change_is_read_back::{Host, done};
use super::a_scope_is_taken_in_turn::text;
use smix_capsule::runner::build_record;
use smix_lease::store::LeaseDir;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PHONE: &str = "00008999-000A11C0FFEE007E";
const OTHER: &str = "00008999-000A11C0FFEE007F";
const ADB: &str = "devices*) echo 'List of devices attached'; exit 0;;";

fn register(host: &Host, alias: &str, id: &str, prefix: Option<&str>) -> serde_json::Value {
    let mut line = vec![
        "sim",
        "register",
        alias,
        "--device",
        id,
        "--kind",
        "physical-ios",
    ];
    if let Some(prefix) = prefix {
        line.extend(["--runner-bundle-prefix", prefix]);
    }
    done(host, &line)
}

fn prefix_file(host: &Host, id: &str) -> PathBuf {
    host.machine.join("runner-bundle-prefix").join(id)
}

fn build_file(host: &Host, id: &str) -> PathBuf {
    host.machine
        .join("runner-builds")
        .join(format!("{id}.json"))
}

/// Every file below `root`, relative to it.
fn files_under(root: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("a directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                found.insert(path.strip_prefix(root).expect("below root").to_path_buf());
            }
        }
    }
    found
}

fn listed_prefix(host: &Host, alias: &str) -> Option<serde_json::Value> {
    let out = host.run(&["sim", "list", "--registered", "--json"]);
    let said: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    let rows = said["devices"].as_array().expect("devices");
    let row = rows.iter().find(|r| r["alias"] == alias).expect(alias);
    row.get("runnerBundlePrefix").cloned()
}

/// The keys of the row the registry holds on disk for `alias`.
fn row_keys(host: &Host, alias: &str) -> BTreeSet<String> {
    let store = smix_store::Store::open(&host.machine.join("devices")).expect("the registry");
    let raw = store
        .sims()
        .get(alias)
        .expect("read")
        .unwrap_or_else(|| panic!("the registry has no {alias}"));
    let row: serde_json::Value = serde_json::from_slice(&raw).expect("a row is json");
    row.as_object()
        .expect("an object")
        .keys()
        .cloned()
        .collect()
}

#[test]
fn a_registered_prefix_is_a_file_under_the_machine_directory_and_no_key_of_the_row() {
    let host = Host::with_adb("prefix-file", ADB);
    register(&host, "bare", OTHER, None);
    let checkout = files_under(host.dir.path());
    assert!(!checkout.is_empty(), "the stand-in tools are files there");

    let said = register(&host, "phone", PHONE, Some("com.example.team"));
    assert_eq!(said["after"]["runnerBundlePrefix"], "com.example.team");
    assert_eq!(
        std::fs::read_to_string(prefix_file(&host, PHONE)).ok(),
        Some("com.example.team".to_string()),
        "the prefix is not at runner-bundle-prefix/<device id> under the machine directory"
    );
    assert_eq!(
        listed_prefix(&host, "phone"),
        Some("com.example.team".into())
    );
    assert_eq!(listed_prefix(&host, "bare"), None);

    let bare = row_keys(&host, "bare");
    assert!(bare.contains("udid"), "{bare:?}");
    assert_eq!(
        row_keys(&host, "phone"),
        bare,
        "a row with a prefix is written with other keys than a row without"
    );

    assert_eq!(
        files_under(host.dir.path()),
        checkout,
        "registering a prefix wrote into the directory the command ran in"
    );
}

#[test]
fn runner_up_and_the_listing_read_the_prefix_from_the_file() {
    let host = Host::with_adb("prefix-file-read", ADB);
    register(&host, "phone", PHONE, Some("com.example.recorded"));
    std::fs::write(prefix_file(&host, PHONE), "com.example.kept").expect("the file is there");

    assert_eq!(
        listed_prefix(&host, "phone"),
        Some("com.example.kept".into())
    );
    // without --app the command stops before it builds or forwards anything
    let up = ["runner", "up", "--device", "phone", "--team", "ZZTEAM0001"];
    let out = host.run(&up);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains(
            "runner up: a runner built by this command is signed as com.example.kept.SmixRunner and \
             com.example.kept.SmixRunnerUITests (registered for phone)"
        ),
        "{said}"
    );

    // the flag is for this build only: what is kept stays as it was
    let out = host.run(&[&up[..], &["--runner-bundle-prefix", "com.example.said"]].concat());
    let said = text(&out);
    assert!(
        said.contains("com.example.said.SmixRunnerUITests (--runner-bundle-prefix)"),
        "{said}"
    );
    assert_eq!(
        std::fs::read_to_string(prefix_file(&host, PHONE)).ok(),
        Some("com.example.kept".to_string())
    );
}

#[test]
fn a_prefix_file_that_does_not_hold_a_prefix_is_an_error_that_names_it() {
    let host = Host::with_adb("prefix-file-unreadable", ADB);
    register(&host, "phone", PHONE, Some("com.example.team"));
    let file = prefix_file(&host, PHONE);
    std::fs::write(&file, "not a prefix").expect("the file is there");

    let lines: [&[&str]; 2] = [
        &["sim", "list", "--registered", "--json"],
        &["runner", "up", "--device", "phone", "--team", "ZZTEAM0001"],
    ];
    let mut refused = 0;
    for line in lines {
        let out = host.run(line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{line:?}: {said}");
        assert!(
            said.contains(&file.display().to_string())
                && said.contains("does not hold a bundle id prefix"),
            "{line:?}: {said}"
        );
        assert!(!said.contains("is signed as"), "{line:?}: {said}");
        refused += 1;
    }
    assert_eq!(refused, 2);
}

#[test]
fn registering_again_without_the_flag_removes_the_file() {
    let host = Host::with_adb("prefix-file-cleared", ADB);
    register(&host, "phone", PHONE, Some("com.example.team"));
    assert!(
        prefix_file(&host, PHONE).is_file(),
        "no file was written for the prefix"
    );

    let said = register(&host, "phone", PHONE, None);
    assert_eq!(said["after"].get("runnerBundlePrefix"), None, "{said}");
    assert!(!prefix_file(&host, PHONE).exists());
    assert_eq!(listed_prefix(&host, "phone"), None);
}

#[test]
fn unregistering_the_last_alias_of_a_device_removes_its_prefix_and_its_build_record() {
    let host = Host::with_adb("prefix-file-unregister", ADB);
    register(&host, "phone", PHONE, Some("com.example.team"));
    register(&host, "same-phone", PHONE, Some("com.example.team"));
    register(&host, "other", OTHER, Some("com.example.other"));
    let leases = LeaseDir::at(host.machine.join("leases"));
    for id in [PHONE, OTHER] {
        let signed = build_record::Signed {
            team: "ZZTEAM0001".into(),
            bundle_prefix: None,
        };
        build_record::write(&leases, id, Some(&signed)).expect("a build record");
    }
    let kept = |id: &str| {
        [prefix_file(&host, id), build_file(&host, id)]
            .iter()
            .filter(|f| f.is_file())
            .count()
    };
    assert_eq!((kept(PHONE), kept(OTHER)), (2, 2));

    done(&host, &["sim", "unregister", "phone"]);
    assert_eq!(
        (kept(PHONE), kept(OTHER)),
        (2, 2),
        "same-phone still names the device"
    );

    done(&host, &["sim", "unregister", "same-phone"]);
    assert_eq!(
        (kept(PHONE), kept(OTHER)),
        (0, 2),
        "the device's last alias is gone and its files are not, or another device's went too"
    );
}

#[test]
fn a_second_alias_registered_without_the_flag_leaves_the_device_s_prefix() {
    let host = Host::with_adb("prefix-file-second-alias", ADB);
    register(&host, "a", PHONE, Some("com.example.a"));
    let said = register(&host, "b", PHONE, None);
    assert_eq!(
        std::fs::read_to_string(prefix_file(&host, PHONE)).ok(),
        Some("com.example.a".to_string()),
        "registering b took away the prefix a was registered with"
    );
    assert_eq!(
        said["after"]["runnerBundlePrefix"], "com.example.a",
        "{said}"
    );
    let mut shown = 0;
    for alias in ["a", "b"] {
        assert_eq!(
            listed_prefix(&host, alias),
            Some("com.example.a".into()),
            "{alias}"
        );
        shown += 1;
    }
    assert_eq!(shown, 2);
}

#[test]
fn a_registration_that_changes_what_another_alias_relies_on_says_so() {
    let host = Host::with_adb("prefix-file-shared", ADB);
    let line = |alias: &str, prefix: Option<&str>| {
        let mut line = vec!["sim", "register", alias, "--device", PHONE];
        line.extend(["--kind", "physical-ios"]);
        if let Some(prefix) = prefix {
            line.extend(["--runner-bundle-prefix", prefix]);
        }
        let out = host.run(&line);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        text(&out)
    };
    let shared = |others: &str, was: &str, now: &str| {
        format!(
            "{PHONE} is also registered as {others}: the runner bundle id prefix kept for it \
             was {was} and is now {now}"
        )
    };
    let alone = line("a", Some("com.example.a"));
    assert!(!alone.contains("is also registered as"), "{alone}");

    let changed = line("b", Some("com.example.b"));
    let want = shared("a", "com.example.a", "com.example.b");
    assert!(changed.contains(&want), "{want:?} missing from: {changed}");

    let same = line("a", Some("com.example.b"));
    assert!(!same.contains("is also registered as"), "{same}");

    // the same alias again without the flag says the whole of its settings
    let removed = line("a", None);
    let want = shared("b", "com.example.b", "none");
    assert!(removed.contains(&want), "{want:?} missing from: {removed}");
    assert!(!prefix_file(&host, PHONE).exists());
}

#[test]
fn the_flag_is_used_when_the_kept_prefix_does_not_read() {
    let host = Host::with_adb("prefix-file-unread-flag", ADB);
    register(&host, "phone", PHONE, Some("com.example.team"));
    let file = prefix_file(&host, PHONE);
    std::fs::write(&file, "not a prefix").expect("the file is there");

    // without --app the command stops before it builds or forwards anything
    let up = ["runner", "up", "--device", "phone", "--team", "ZZTEAM0001"];
    let out = host.run(&[&up[..], &["--runner-bundle-prefix", "com.example.said"]].concat());
    let said = text(&out);
    assert!(
        said.contains("com.example.said.SmixRunnerUITests (--runner-bundle-prefix)"),
        "a kept prefix that does not read stopped a command that was given one: {said}"
    );
    assert!(said.contains("no --app passed"), "{said}");
    let unread = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(
        unread.contains(&file.display().to_string())
            && unread.contains("does not hold a bundle id prefix"),
        "the file that does not read is not named on stderr: {unread}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).ok(),
        Some("not a prefix".to_string())
    );
}

#[test]
fn a_kept_prefix_that_does_not_read_is_written_over_and_called_unreadable() {
    let host = Host::with_adb("prefix-file-unread-shared", ADB);
    register(&host, "a", PHONE, Some("com.example.a"));
    register(&host, "b", PHONE, None);
    let file = prefix_file(&host, PHONE);
    std::fs::write(&file, "not a prefix").expect("the file is there");

    let line = ["sim", "register", "a", "--device", PHONE];
    let flags = ["--kind", "physical-ios", "--runner-bundle-prefix"];
    let out = host.run(&[&line[..], &flags[..], &["com.example.a"]].concat());
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let want = format!(
        "{PHONE} is also registered as b: the runner bundle id prefix kept for it was \
         unreadable and is now com.example.a"
    );
    assert!(said.contains(&want), "{want:?} missing from: {said}");
    assert_eq!(
        std::fs::read_to_string(&file)
            .ok()
            .as_deref()
            .map(str::trim),
        Some("com.example.a"),
        "the file that did not read was left as it was"
    );
}
