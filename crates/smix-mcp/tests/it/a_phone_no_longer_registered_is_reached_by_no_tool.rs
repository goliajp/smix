//! A phone whose registration is removed while a session is bound to it is no
//! longer that session's to reach: every tool asks the registry again. The
//! only adb writes down what it was asked and fails, so no phone is reached.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_registered_phone::{PHONE, bound_to, register};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::a_scope_keeps_every_tool_off_its_devices::{asked, driving, once_idle};
use super::an_android_device_of_another_session_is_not_taken::{brought_up_on, serve_idling};
use super::server::Server;
use serde_json::json;
use smix_lease::store::{LeaseDir, read};
use smix_simctl::registry::SimRegistry;
use std::path::Path;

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
    let sent = asked(machine);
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
            name == "smix_use" || said.contains("nothing was sent to it"),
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
    assert_eq!(asked(machine), sent);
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
    let sent = asked(machine.path());
    let said = tree(&mut server, 2);
    assert!(said.contains("could not be read"), "{said}");
    assert!(said.contains(PHONE), "{said}");
    assert_eq!(asked(machine.path()), sent);
}

#[test]
fn an_idle_phone_no_longer_registered_is_unbound_and_left_alone() {
    let machine = tempfile::tempdir().expect("test machine directory");
    register(machine.path(), "mcp-phone");
    let mut server = serve_idling(machine.path(), Some("mcp-phone"), 1, "4s");
    let host_side = driven_by(&mut server, machine.path());
    unregister(machine.path());
    let sent = asked(machine.path());
    let said = once_idle(machine.path());
    assert!(
        said.contains(&format!("{PHONE} was unbound after")),
        "{said}"
    );
    assert!(said.contains(OWNER), "{said}");
    assert_eq!(asked(machine.path()), sent);
    assert_ne!(holder(machine.path()), Some(server.pid()));
    assert!(host_side.runs());
}
