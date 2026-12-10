//! Only a physical iPhone has a runner bundle id prefix, and a build
//! record. A device of any other kind is registered, listed, driven and
//! unregistered without its id being judged as the name of either file: an
//! Android device over TCP has an id no file is named by.

use super::a_device_change_is_read_back::{Host, done};
use super::a_scope_is_taken_in_turn::text;

const OVER_TCP: &str = "192.168.1.20:5555";
const ADB: &str = "devices*) echo 'List of devices attached'; exit 0;;";

fn listed(host: &Host, alias: &str) -> Option<serde_json::Value> {
    let out = host.run(&["sim", "list", "--registered", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    let rows = said["devices"].as_array().expect("devices");
    rows.iter().find(|r| r["alias"] == alias).cloned()
}

#[test]
fn an_android_device_over_tcp_is_registered_listed_driven_and_unregistered() {
    let host = Host::with_adb("no-prefix-over-tcp", ADB);
    let register = ["sim", "register", "w", "--device", OVER_TCP];
    let said = done(
        &host,
        &[&register[..], &["--kind", "physical-android"]].concat(),
    );
    assert_eq!(said["device"]["id"], OVER_TCP, "{said}");
    assert_eq!(said["after"].get("runnerBundlePrefix"), None, "{said}");

    let row = listed(&host, "w").expect("w is not listed");
    assert_eq!(row["id"], OVER_TCP, "{row}");
    assert_eq!(row.get("runnerBundlePrefix"), None, "{row}");

    // a flag the Android path refuses: the command gets as far as its own refusal
    let out = host.run(&["runner", "up", "--device", "w", "--supervise"]);
    let up = text(&out);
    assert!(up.contains("does not implement --supervise"), "{up}");
    assert!(!up.contains("is not addressable"), "{up}");

    done(&host, &["sim", "unregister", "w"]);
    assert_eq!(listed(&host, "w"), None);
    let mut untouched = 0;
    for kept in ["runner-bundle-prefix", "runner-builds"] {
        assert!(!host.machine.join(kept).exists(), "{kept} was made");
        untouched += 1;
    }
    assert_eq!(untouched, 2);
}

#[test]
fn an_iphone_whose_id_cannot_name_a_file_is_refused_before_its_row_is_written() {
    let host = Host::with_adb("no-prefix-bad-iphone-id", ADB);
    let register = [
        "sim",
        "register",
        "p",
        "--device",
        "00008999:000A11C0FFEE007E",
    ];
    let register = [&register[..], &["--kind", "physical-ios"]].concat();
    let with_prefix = [
        &register[..],
        &["--runner-bundle-prefix", "com.example.team"],
    ]
    .concat();
    let mut refused = 0;
    for line in [register, with_prefix] {
        let out = host.run(&line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{line:?}: {said}");
        assert!(
            said.contains("00008999:000A11C0FFEE007E") && said.contains("nothing was registered"),
            "{line:?}: {said}"
        );
        assert_eq!(
            listed(&host, "p"),
            None,
            "{line:?} was refused and left a row behind"
        );
        refused += 1;
    }
    assert_eq!(refused, 2);
}
