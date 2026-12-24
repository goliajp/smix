//! A phone whose registration is removed while a session is bound to it is no
//! longer that session's to reach: every tool asks the registry again. The
//! only adb writes down what it was asked and fails, so no phone is reached.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_registered_phone::{PHONE, bound_to, register};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::a_scope_keeps_every_tool_off_its_devices::{asked as adb_asked, driving, once_idle};
use super::an_android_device_of_another_session_is_not_taken::{brought_up_on, serve_idling};
use super::bound_runner::screen;
use super::plain_runner::{Answer, Asked, runner_that};
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, read};
use smix_simctl::registry::SimRegistry;
use std::path::Path;
use std::time::{Duration, Instant};

const OWNER: &str = "is for the phone's owner to decide: ask them first";

fn unregister(machine: &Path) {
    SimRegistry::unregister(&machine.join("devices"), "mcp-phone").expect("it was registered");
}

/// The error of a tool that reads the screen.
fn tree(server: &mut Server, id: u32) -> String {
    let (reply, _) = tool(server, id, "smix_tree", json!({}));
    let said = reply["error"]["message"].as_str();
    said.unwrap_or_else(|| panic!("no runner answers here: {reply}"))
        .into()
}

/// The phone's runner is recorded, and a tool of the server was let through to
/// it: the session holds the phone. Nothing answers on the port.
fn driven_by(server: &mut Server, machine: &Path) -> StandIn {
    let leases = LeaseDir::at(machine.join("leases"));
    let host_side = brought_up_on(PHONE, machine, &leases, 1);
    let said = tree(server, 2);
    assert!(said.contains("never answered at"), "{said}");
    assert_eq!(holder(machine), Some(server.pid()), "{said}");
    host_side
}

fn holder(machine: &Path) -> Option<u32> {
    let leases = LeaseDir::at(machine.join("leases"));
    read(&leases, PHONE).expect("reads").map(|l| l.holder.pid)
}

#[test]
fn every_tool_is_refused_by_name_and_a_release_leaves_the_phone_alone() {
    let (mut server, machine) = bound_to("mcp-phone");
    let machine = machine.path();
    let host_side = driven_by(&mut server, machine);

    unregister(machine);
    let sent = adb_asked(machine);
    let mut refused = 0;
    let others = driving(PHONE)
        .into_iter()
        .filter(|(name, _)| *name != "smix_release");
    for (id, (name, arguments)) in (3..).zip(others) {
        let (reply, _) = tool(&mut server, id, name, arguments);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        let owner = said.find(OWNER);
        let command = said.find(&format!("smix sim register <name> --device {PHONE}"));
        assert!(owner.is_some() && owner < command, "{name}: {reply}");
        // smix_use looks the name up afresh; the others were bound to it
        assert!(
            name == "smix_use" || said.contains("nothing more was sent to it"),
            "{name}: {reply}"
        );
        refused += 1;
    }
    assert_eq!(refused, 22);

    let (reply, _) = tool(&mut server, 40, "smix_release", json!({}));
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["verified"], false, "{reply}");
    let said = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(said.contains("runner was left as it is"), "{reply}");
    assert!(said.contains("lease on it was given back"), "{reply}");
    assert!(said.contains(OWNER), "{reply}");
    assert_ne!(holder(machine), Some(server.pid()));
    let (state, _) = tool(&mut server, 41, "smix_session_state", json!({}));
    assert!(!state.to_string().contains(PHONE), "{state}");
    assert_eq!(adb_asked(machine), sent);
    assert!(host_side.runs());
}

#[test]
fn a_phone_registered_again_is_reached_again() {
    let (mut server, machine) = bound_to("mcp-phone");
    let before = tree(&mut server, 2);
    unregister(machine.path());
    let refused = tree(&mut server, 3);
    assert!(refused.contains(OWNER), "{refused}");
    register(machine.path(), "another-name");
    assert_eq!(tree(&mut server, 4), before);
}

#[test]
fn a_registry_that_does_not_read_lets_no_tool_reach_a_phone() {
    let (mut server, machine) = bound_to("mcp-phone");
    let book = machine.path().join("devices/sims.json");
    std::fs::write(book, "not a registry").expect("written");
    let sent = adb_asked(machine.path());
    let said = tree(&mut server, 2);
    assert!(said.contains("could not be read"), "{said}");
    assert!(said.contains(PHONE), "{said}");
    assert_eq!(adb_asked(machine.path()), sent);
}

#[test]
fn an_idle_phone_no_longer_registered_is_unbound_and_left_alone() {
    let machine = tempfile::tempdir().expect("test machine directory");
    register(machine.path(), "mcp-phone");
    let mut server = serve_idling(machine.path(), Some("mcp-phone"), 1, "4s");
    let host_side = driven_by(&mut server, machine.path());
    unregister(machine.path());
    let sent = adb_asked(machine.path());
    let said = once_idle(machine.path());
    assert!(
        said.contains(&format!("{PHONE} was unbound after")),
        "{said}"
    );
    assert!(said.contains(OWNER), "{said}");
    assert_eq!(adb_asked(machine.path()), sent);
    assert_ne!(holder(machine.path()), Some(server.pid()));
    assert!(host_side.runs());
}

/// A server bound to the phone, whose runner shows a screen without what is
/// looked for. Its second `/tree` is answered `held` later, and finds the
/// phone unregistered when `removes`.
fn looking(machine: &Path, removes: bool, held: Duration) -> (Server, Asked) {
    register(machine, "mcp-phone");
    let there = machine.to_path_buf();
    let (port, asked) = runner_that(move |path, _, earlier| match path {
        "/tree" if earlier == 1 => {
            if removes {
                unregister(&there);
            }
            screen(&["other"]).held_for(held)
        }
        "/tree" => screen(&["other"]),
        "/find" => Answer::new("200 OK", r#"{"found":false}"#),
        _ => Answer::new("200 OK", r#"{"ok":true}"#),
    });
    let server = serve_idling(machine, Some("mcp-phone"), port, "10m");
    (server, asked)
}

fn see(id: u32) -> serde_json::Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
        "name": "smix_assert_visible",
        "arguments": {"id": "missing", "timeoutMs": 40_000}
    }})
}

/// How often the runner was asked for the screen.
fn looks(asked: &Asked) -> usize {
    let targets = asked.targets();
    targets
        .iter()
        .filter(|t| t.starts_with("GET /tree"))
        .count()
}

#[test]
fn a_tool_that_waits_ends_once_the_registration_is_gone() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let (mut server, asked) = looking(machine.path(), true, Duration::ZERO);
    let began = Instant::now();
    let reply = server.call(see(2));
    assert!(began.elapsed() < Duration::from_secs(20), "{reply}");
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains(OWNER), "{reply}");
    assert_eq!(looks(&asked), 2, "{:?}", asked.targets());
}

#[test]
fn a_use_that_waited_for_another_tool_asks_after_the_wait() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let (mut server, asked) = looking(machine.path(), false, Duration::from_secs(4));
    server.notify(see(2));
    let began = Instant::now();
    while looks(&asked) < 2 {
        assert!(began.elapsed() < Duration::from_secs(20), "it never looked");
        std::thread::sleep(Duration::from_millis(20));
    }
    server.notify(
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "smix_use", "arguments": {"udid": "mcp-phone", "bundleId": "com.example.app"}
        }}),
    );
    // the name is resolved before the wait for the other tool
    std::thread::sleep(Duration::from_millis(1500));
    unregister(machine.path());
    let sent = adb_asked(machine.path());
    let mut replies = [server.answer(), server.answer()];
    replies.sort_by_key(|r| r["id"].as_u64());
    for reply in &replies {
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(said.contains(OWNER), "{reply}");
        assert!(said.contains("nothing more was sent to it"), "{reply}");
    }
    assert_eq!(adb_asked(machine.path()), sent);
}

#[test]
fn a_name_that_is_the_phone_s_serial_does_not_stand_in_for_it() {
    let (mut server, machine) = bound_to("mcp-phone");
    unregister(machine.path());
    let another = json!({"deviceName": "Another phone", "kind": "physicalAndroid",
        "udid": "R5CT0001FAKE", "runtime": "", "deviceType": ""});
    SimRegistry::register(
        &machine.path().join("devices"),
        PHONE,
        serde_json::from_value(another).expect("a registry row"),
    )
    .expect("registered");
    let said = tree(&mut server, 2);
    assert!(said.contains(OWNER), "{said}");
}

// the checkout's book still has the phone, and it is not the machine's
#[test]
fn a_registry_that_does_not_read_lets_no_use_bind_a_phone() {
    let machine = tempfile::tempdir().expect("test machine directory");
    let machine = machine.path();
    register(machine, "mcp-phone");
    let phone = json!({"deviceName": "My phone", "kind": "physicalAndroid",
        "udid": PHONE, "runtime": "", "deviceType": ""});
    SimRegistry::register(
        &machine.join(".smix"),
        "mcp-phone",
        serde_json::from_value(phone).expect("a registry row"),
    )
    .expect("registered in the checkout");
    let mut server = serve_idling(machine, None, 1, "10m");
    let devices = machine.join("devices");
    let _ = std::fs::remove_dir_all(devices.join("kv"));
    std::fs::write(devices.join("sims.json"), "not a registry").expect("written");
    let sent = adb_asked(machine);
    let use_it = json!({"udid": "mcp-phone", "bundleId": "com.example.app"});
    let (reply, _) = tool(&mut server, 2, "smix_use", use_it);
    let said = reply["error"]["message"].as_str().unwrap_or_default();
    assert!(said.contains("could not be read"), "{reply}");
    assert_eq!(adb_asked(machine), sent);
}

// red when only the tool asks and not each thing it has adb do
#[test]
fn a_tool_that_asks_adb_twice_does_not_ask_the_second_time() {
    let (mut server, machine) = bound_to("mcp-phone");
    let machine = machine.path();
    let adb = machine.join("sdk/platform-tools/adb");
    let stand_in = std::fs::read_to_string(&adb).expect("the stand-in adb");
    let devices = machine.join("devices").display().to_string();
    let lose = format!(
        "case \"$*\" in *force-stop*) mv '{devices}' '{devices}.away'; exit 0;; esac\nexit 1"
    );
    let script = stand_in.replace("exit 1", &lose);
    std::fs::write(&adb, script).expect("the stand-in is written");
    let stop = json!({"bundleId": "com.example.app"});
    let (reply, _) = tool(&mut server, 2, "smix_stop_app", stop);
    // it was stopped while it was registered; whether it is gone was not asked
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["verified"], false, "{reply}");
    let said = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(said.contains(OWNER), "{reply}");
    let asked = adb_asked(machine);
    assert!(
        asked
            .lines()
            .last()
            .is_some_and(|l| l.contains("force-stop")),
        "{asked:?}"
    );
}
