//! `smix_use` on an Android emulator, over stdio. The machine directory is
//! the test's own and the only adb fails, so no emulator is reached: what a
//! bring-up on a real one does is not shown here.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::server::Server;
use serde_json::{Value, json};
use tempfile::TempDir;

const PHONE: &str = "R5CT0000FAKE";

/// A server whose machine directory has one device registered, the phone
/// `mcp-phone`.
fn started(udid: Option<&str>, port: u16) -> (Server, TempDir) {
    let machine = tempfile::tempdir().expect("test machine directory");
    let phone = json!({"deviceName": "My phone", "kind": "physicalAndroid",
        "udid": PHONE, "runtime": "", "deviceType": ""});
    smix_simctl::registry::SimRegistry::register(
        &machine.path().join("devices"),
        "mcp-phone",
        serde_json::from_value(phone).expect("a registry row"),
    )
    .expect("register in the test's machine directory");
    let home = machine.path().display().to_string();
    let mut env = vec![
        ("HOME", home.clone()),
        ("SMIX_MACHINE_DIR", home),
        ("SMIX_RUNNER_PORT", port.to_string()),
    ];
    env.extend(udid.map(|udid| ("SMIX_UDID", udid.to_string())));
    (Server::start_with(&env).shaken(), machine)
}

fn state(server: &mut Server) -> Value {
    let (reply, _) = tool(server, 9, "smix_session_state", json!({}));
    let text = reply["result"]["content"][0]["text"].as_str();
    serde_json::from_str(text.expect("a text")).expect("json")
}

#[test]
fn an_emulator_adb_does_not_list_is_not_bound() {
    let (mut server, _machine) = started(None, 1);
    let use_it = json!({"udid": "emulator-6600", "bundleId": "com.example.app"});
    let (reply, _) = tool(&mut server, 2, "smix_use", use_it);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(
        said.starts_with("runner up: ") && said.contains("adb"),
        "{reply}"
    );
    assert!(said.contains("emulator-6600"), "{reply}");
    assert_eq!(state(&mut server), json!({"bound": false}));
}

#[test]
fn a_device_named_at_startup_is_bound_as_what_it_is() {
    let (mut server, _machine) = started(Some("emulator-6600"), 6601);
    assert_eq!(
        state(&mut server),
        json!({"bound": true, "udid": "emulator-6600", "kind": "emulator",
            "platform": "android", "port": 6601})
    );
    assert_eq!(state(&mut started(None, 6601).0), json!({"bound": false}));
}

#[test]
fn a_registered_phone_is_bound_neither_at_startup_nor_by_smix_use() {
    let mut named = 0;
    for name in ["mcp-phone", PHONE] {
        let (mut server, _machine) = started(Some(name), 6601);
        assert_eq!(state(&mut server), json!({"bound": false}), "{name}");
        let use_it = json!({"udid": name, "bundleId": "com.example.app"});
        let (reply, _) = tool(&mut server, 2, "smix_use", use_it);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains("does not drive a phone yet"), "{reply}");
        assert_eq!(state(&mut server), json!({"bound": false}), "{name}");
        named += 1;
    }
    assert_eq!(named, 2);
}

/// Without a port in the environment the port is the one of the runner smix
/// brought up on the device, then its platform's usual one.
#[test]
fn a_device_named_at_startup_without_a_port_is_found_where_its_runner_is() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let leases = smix_lease::store::LeaseDir::at(machine.path().join("leases"));
    let host_side = StandIn::called("adb-shell", machine.path());
    let runner = smix_lease::Resource::AndroidRunner {
        port: 6603,
        serial: "emulator-6602".into(),
        proc: host_side.proc.clone(),
        bundle: None,
    };
    smix_lease::store::add_resource(&leases, "emulator-6602", runner).expect("record the runner");
    let sim = "00000000-0000-4000-8000-0000000006B1";
    let row = json!({"deviceName": "sim", "kind": "simulator", "udid": sim,
        "runtime": "", "deviceType": ""});
    smix_simctl::registry::SimRegistry::register(
        &machine.path().join("devices"),
        "sim",
        serde_json::from_value(row).expect("a registry row"),
    )
    .expect("register in the test's machine directory");
    let mut found = 0;
    for (udid, port) in [
        ("emulator-6602", 6603),
        ("emulator-6600", 28080),
        (sim, 22087),
    ] {
        let mut server = Server::from_command(
            Server::command()
                .env("ANDROID_ADB_SERVER_PORT", "1")
                .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
                .env_remove("ANDROID_SDK_ROOT")
                .env_remove("SMIX_RUNNER_PORT")
                .env("HOME", machine.path())
                .env("SMIX_MACHINE_DIR", machine.path())
                .env("SMIX_UDID", udid)
                .stderr(std::process::Stdio::null()),
        );
        server.initialize();
        assert_eq!(state(&mut server)["port"], port, "{udid}");
        found += 1;
    }
    assert_eq!(found, 3);
}

#[test]
fn the_devices_are_listed_without_the_list_that_did_not_read() {
    let (mut server, _machine) = started(None, 1);
    let (reply, _) = tool(&mut server, 2, "smix_devices", json!({}));
    let said = reply["result"]["content"].as_array().expect("content");
    let rows: Vec<Value> =
        serde_json::from_str(said[0]["text"].as_str().expect("a text")).expect("an array");
    let phones: Vec<&Value> = rows.iter().filter(|r| r["udid"] == PHONE).collect();
    assert_eq!(phones.len(), 1, "{reply}");
    assert_eq!(phones[0]["usable"], false, "{reply}");
    assert_eq!(phones[0]["alias"], "mcp-phone", "{reply}");
    let unread = said[1]["text"].as_str().expect("a second text");
    assert!(
        unread.contains("the Android emulators could not be read"),
        "{reply}"
    );
}
