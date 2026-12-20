//! A device that was made, erased or deleted is asked for again.
//!
//! `sim create` printed the UDID simctl had answered with, and `sim delete`
//! printed `deleted:` once simctl or avdmanager had exited 0. Each now
//! reads the device list, or the AVD's own file, after it acted. Here the
//! command does make and remove something, against stand-ins for `xcrun`,
//! `adb` and `avdmanager`, and the list it reads afterwards is made to
//! agree, to disagree and to fail. Every identifier is of a made-up shape.

use super::a_device_change_is_read_back::{Host, done, read_back, reason_of};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{LIST_FAILS, SIMULATOR, simulator};
use super::every_command_answers_in_json::executable;
use serde_json::json;
use smix_lease::owners::created::created;
use std::process::Output;

/// The UDID the stand-in `simctl create` answers with.
const MADE: &str = "5A5A5A5A-0000-4000-8000-00000000C4EA";
const RUNTIME: &str = "com.apple.CoreSimulator.SimRuntime.iOS-26-5";
pub(super) const AVD: &str = "made-up-avd";
const IMAGE: &str = "system-images;android-37.0;default;arm64-v8a";

/// The arms of a host whose one simulator is there while the file `made`
/// is: `create` and `delete` each run a line of shell and exit 0, and the
/// device list fails while `list-fails` is there.
fn a_host_that_makes(host: &Host, on_create: &str, on_delete: &str) {
    let fill = |line: &str| {
        line.replace("{made}", &host.at("made"))
            .replace("{fails}", &host.at("list-fails"))
    };
    host.xcrun(&format!(
        "simctl\\ create*) {on_create}; echo '{MADE}'; exit 0;;\n\
         simctl\\ delete*) {on_delete}; exit 0;;\n\
         simctl\\ list\\ runtimes*) echo '{{\"runtimes\":[{{\"identifier\":\"{RUNTIME}\",\
         \"name\":\"iOS 26.5\",\"version\":\"26.5\",\"isAvailable\":true}}]}}'; exit 0;;\n\
         simctl\\ list\\ devices*) \
         if [ -e '{fails}' ]; then echo '{LIST_FAILS}' >&2; exit 1; fi; \
         if [ ! -e '{made}' ]; then echo '{{\"devices\":{{}}}}'; exit 0; fi; \
         echo '{{\"devices\":{{\"{RUNTIME}\":[{{\"udid\":\"{MADE}\",\"name\":\"made-up phone\",\
         \"state\":\"Shutdown\",\"isAvailable\":true}}]}}}}'; exit 0;;",
        on_create = fill(on_create),
        on_delete = fill(on_delete),
        fails = host.at("list-fails"),
        made = host.at("made"),
    ));
}

const CREATE: [&str; 7] = [
    "sim",
    "create",
    "--ios",
    "--profile",
    "iPhone 16",
    "--name",
    "made-up phone",
];

fn made() -> serde_json::Value {
    json!({ "id": MADE, "kind": "simulator" })
}

/// The index of the one call that starts with `call`, and of the last
/// reading of the device list.
fn acted_then_listed(asked: &[String], call: &str) -> (usize, usize) {
    let acts: Vec<usize> = (0..asked.len())
        .filter(|i| asked[*i].starts_with(call))
        .collect();
    assert_eq!(acts.len(), 1, "calls of `{call}`: {asked:?}");
    let listed = asked
        .iter()
        .rposition(|l| l.starts_with("simctl list devices"))
        .unwrap_or_else(|| panic!("the device list was never read: {asked:?}"));
    (acts[0], listed)
}

/// A new simulator is looked for in the device list, and a list without
/// it, or one that could not be read, is what the result says.
#[test]
fn a_created_simulator_is_read_back_from_the_device_list() {
    let cases = [
        ("touch '{made}'", Ok(())),
        (":", Err(format!("simctl does not list {MADE}"))),
        ("touch '{made}' '{fails}'", Err(LIST_FAILS.to_string())),
    ];
    let mut read = 0;
    for (on_create, want) in cases {
        let host = Host::new("sim-create");
        a_host_that_makes(&host, on_create, ":");
        let said = done(&host, &CREATE);
        assert_eq!(said["device"], made(), "{said}");
        read_back(&said, want.as_ref().map(|_| ()).map_err(String::as_str));
        let asked = host.asked_xcrun();
        let (create, listed) = acted_then_listed(&asked, "simctl create");
        assert_eq!(
            asked[create],
            format!("simctl create made-up phone iPhone 16 {RUNTIME}"),
            "{asked:?}"
        );
        assert!(
            create < listed,
            "the device list was not read after the create: {asked:?}"
        );
        // made either way, so `sim delete` may remove it
        let record = created(&host.machine, MADE).expect("the record reads");
        assert_eq!(
            record.map(|r| r.platform),
            Some("ios".to_string()),
            "smix did not record that it made {MADE}"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// Without `--json` the last line is the UDID alone, whatever was read.
#[test]
fn a_created_simulator_s_udid_is_the_last_line_of_the_text() {
    let mut read = 0;
    // a simulator the list does not hold fails the create
    for (on_create, exit) in [("touch '{made}'", 0), (":", 1)] {
        let host = Host::new("sim-create-text");
        a_host_that_makes(&host, on_create, ":");
        let out = host.run(&CREATE);
        assert_eq!(out.status.code(), Some(exit), "{}", text(&out));
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(stdout.lines().last(), Some(MADE), "{}", text(&out));
        assert_eq!(
            stdout
                .lines()
                .filter(|l| l.starts_with("created: simulator made-up phone"))
                .count(),
            1,
            "{}",
            text(&out)
        );
        read += 1;
    }
    assert_eq!(read, 2);
}

/// A deleted simulator is looked for in the device list once more, and
/// one simctl still lists is not called gone.
#[test]
fn a_deleted_simulator_is_read_back_from_the_device_list() {
    let cases = [
        ("rm -f '{made}'", Ok(())),
        (":", Err(format!("simctl still lists {MADE}"))),
        ("touch '{fails}'", Err(LIST_FAILS.to_string())),
    ];
    let mut read = 0;
    for (on_delete, want) in cases {
        let host = Host::new("sim-delete");
        a_host_that_makes(&host, "touch '{made}'", on_delete);
        read_back(&done(&host, &CREATE), Ok(()));
        let said = done(&host, &["sim", "delete", "--device", MADE]);
        assert_eq!(said["device"], made(), "{said}");
        read_back(&said, want.as_ref().map(|_| ()).map_err(String::as_str));
        let asked = host.asked_xcrun();
        let (delete, listed) = acted_then_listed(&asked, "simctl delete");
        assert_eq!(asked[delete], format!("simctl delete {MADE}"), "{asked:?}");
        assert!(
            delete < listed,
            "the device list was not read after the delete: {asked:?}"
        );
        assert_eq!(
            created(&host.machine, MADE)
                .map(|r| r.is_some())
                .map_err(|e| e.to_string()),
            Ok(false),
            "the record that smix made {MADE} outlived it"
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// Nothing reports what an erase left, so the result says the table's
/// reason once simctl took the erase, and says nothing when it did not.
#[test]
fn an_erase_simctl_took_says_the_table_s_reason() {
    let host = Host::new("sim-erase");
    host.xcrun(&simulator(&host));
    let said = done(&host, &["sim", "erase", "--device", SIMULATOR]);
    assert_eq!(
        said["device"],
        json!({ "id": SIMULATOR, "kind": "simulator" }),
        "{said}"
    );
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], reason_of("sim erase"), "{said}");
    assert!(said["after"].is_null(), "{said}");
    let erases = |host: &Host| {
        host.asked_xcrun()
            .iter()
            .filter(|l| **l == format!("simctl erase {SIMULATOR}"))
            .count()
    };
    assert_eq!(erases(&host), 1, "{:?}", host.asked_xcrun());

    let host = Host::new("sim-erase-refused");
    host.xcrun(&format!(
        "simctl\\ erase*) echo 'Unable to erase a made-up phone' >&2; exit 1;;\n{}",
        simulator(&host)
    ));
    let out = host.run(&["sim", "erase", "--device", SIMULATOR, "--json"]);
    assert_eq!(erases(&host), 1, "{:?}", host.asked_xcrun());
    assert_ne!(out.status.code(), Some(0), "{}", text(&out));
    let said = text(&out);
    assert!(said.contains("Unable to erase a made-up phone"), "{said}");
    assert!(
        !said.contains("\"verified\""),
        "an erase simctl refused printed a result: {said}"
    );
}

/// A host with an SDK that has the image, an `avdmanager` whose `create`
/// and `delete` each run a line of shell and exit 0, and an `adb` that
/// lists no device.
pub(super) fn a_host_with_avdmanager(tag: &str, on_create: &str, on_delete: &str) -> Host {
    let host = Host::with_adb(tag, "devices*) echo 'List of devices attached'; exit 0;;");
    let sdk = host.dir.path().join("sdk");
    std::fs::create_dir_all(sdk.join("system-images/android-37.0/default/arm64-v8a"))
        .expect("the temp dir is writable");
    std::fs::create_dir_all(host.dir.path().join("avd")).expect("the temp dir is writable");
    let bin = sdk.join("cmdline-tools/latest/bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    let ini = host.at(&format!("avd/{AVD}.ini"));
    executable(
        &bin.join("avdmanager"),
        &format!(
            "#!/bin/sh\n\
             echo \"$*\" >> '{log}'\n\
             case \"$*\" in\n\
             create*) read answer; {on_create}; exit 0;;\n\
             delete*) {on_delete}; exit 0;;\n\
             esac\n\
             exit 1\n",
            log = host.at("avdmanager.log"),
            on_create = on_create.replace("{ini}", &ini),
            on_delete = on_delete.replace("{ini}", &ini),
        ),
    );
    host
}

/// `smix` on `host`, with the adb server's port set to one nothing
/// listens on: an adb server this machine runs is never asked.
fn with_no_adb_server(host: &Host, args: &[&str]) -> Output {
    let port = super::nobody_listens::nobody_listens();
    host.command(args)
        .env("ANDROID_ADB_SERVER_PORT", &port)
        .output()
        .expect("smix runs")
}

fn asked_avdmanager(host: &Host) -> Vec<String> {
    std::fs::read_to_string(host.at("avdmanager.log"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

pub(super) const CREATE_AVD: [&str; 10] = [
    "sim",
    "create",
    "--android",
    "--image",
    IMAGE,
    "--profile",
    "pixel_8",
    "--name",
    AVD,
    "--json",
];

/// An AVD is its own file under the AVD home: the result of a create and
/// of a delete says what that file was found to be, and an avdmanager
/// that exited 0 having written or removed nothing is not believed.
#[test]
fn an_avd_made_and_deleted_is_read_from_its_own_file() {
    let host = a_host_with_avdmanager("avd", "touch '{ini}'", "rm -f '{ini}'");
    let ini = host.at(&format!("avd/{AVD}.ini"));
    let out = with_no_adb_server(&host, &CREATE_AVD);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = super::a_device_change_is_read_back::result(&out, "smix sim create --android");
    assert_eq!(said["verb"], "sim create", "{said}");
    read_back(&said, Ok(()));
    // an AVD that is off is not a device anything can address
    assert!(said["device"].is_null(), "{said}");
    assert_eq!(said["after"], json!({ "avd": AVD, "file": ini }), "{said}");
    assert_eq!(
        asked_avdmanager(&host),
        [format!("create avd -n {AVD} -k {IMAGE} -d pixel_8")]
    );
    let record = created(&host.machine, AVD).expect("the record reads");
    assert_eq!(record.map(|r| r.platform), Some("android".to_string()));

    let out = with_no_adb_server(&host, &["sim", "delete", "--device", AVD, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = super::a_device_change_is_read_back::result(&out, "smix sim delete");
    assert_eq!(said["verb"], "sim delete", "{said}");
    read_back(&said, Ok(()));
    assert!(said["device"].is_null(), "{said}");
    assert!(!std::path::Path::new(&ini).exists(), "{ini} is still there");
    assert_eq!(asked_avdmanager(&host).len(), 2);
    assert_eq!(asked_avdmanager(&host)[1], format!("delete avd -n {AVD}"));
    assert_eq!(
        created(&host.machine, AVD)
            .map(|r| r.is_some())
            .map_err(|e| e.to_string()),
        Ok(false)
    );
}

#[test]
fn an_avdmanager_that_exits_0_having_done_nothing_is_not_believed() {
    let host = a_host_with_avdmanager("avd-nothing-made", ":", ":");
    let out = with_no_adb_server(&host, &CREATE_AVD);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("avdmanager did not create"), "{said}");
    assert!(!said.contains("\"verified\""), "{said}");
    assert_eq!(
        created(&host.machine, AVD)
            .map(|r| r.is_some())
            .map_err(|e| e.to_string()),
        Ok(false)
    );

    let host = a_host_with_avdmanager("avd-nothing-removed", "touch '{ini}'", ":");
    let out = with_no_adb_server(&host, &CREATE_AVD);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let out = with_no_adb_server(&host, &["sim", "delete", "--device", AVD, "--json"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("avdmanager left"), "{said}");
    assert!(!said.contains("\"verified\""), "{said}");
    assert_eq!(
        created(&host.machine, AVD)
            .map(|r| r.is_some())
            .map_err(|e| e.to_string()),
        Ok(true),
        "the record that smix made {AVD} was dropped though the AVD is still there"
    );
}
