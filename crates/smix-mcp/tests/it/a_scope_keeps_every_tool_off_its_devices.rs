//! A device in a scope somebody holds (`smix lease acquire`) is theirs while
//! they hold it, also between two of their commands, when the ledger names
//! nobody: no tool reaches it, takes its lease or stops its runner. What a
//! session had of the device before is given back without touching it.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_registered_phone::{PHONE, bound_to};
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::an_android_device_of_another_session_is_not_taken::{
    OURS, adb, brought_up, machine, serve, serve_idling,
};
use super::server::Server;
use serde_json::{Value, json};
use smix_lease::scope::{DEFAULT_IDLE_SECS, Request, ScopeDir};
use smix_lease::store::{LeaseDir, collect_facts, read, set_holder};
use std::path::Path;
use std::time::{Duration, Instant};

/// Put `device` in a scope that `session` holds as `somebody`.
pub(super) fn held_by_somebody(machine: &Path, device: &str, session: &StandIn) {
    let request = Request {
        holder: "somebody".into(),
        wait: false,
        idle_secs: DEFAULT_IDLE_SECS,
        until: None,
        pid: Some(session.proc.clone()),
        asking: session.proc.clone(),
    };
    let now = smix_lease::store::now_rfc3339();
    ScopeDir::at(machine.join("scopes"))
        .update("theirs", |scope| {
            scope.devices = vec![device.to_string()];
            scope.acquire(&request, now.parse().expect("a time"))
        })
        .expect("the scope")
        .expect("held");
}

/// Every tool that reaches the device `udid`, with arguments it takes.
pub(super) fn driving(udid: &str) -> Vec<(&'static str, Value)> {
    let app = json!({"bundleId": "com.example.app"});
    let go = json!({"id": "go"});
    vec![
        ("smix_assert_not_visible", go.clone()),
        ("smix_assert_visible", go.clone()),
        ("smix_clear_app_data", app.clone()),
        ("smix_describe", json!({})),
        ("smix_diagnostic_dump", json!({})),
        ("smix_double_tap", go.clone()),
        (
            "smix_drag",
            json!({"from": {"id": "go"}, "to": {"id": "on"}}),
        ),
        ("smix_fill", json!({"target": {"id": "go"}, "text": "hi"})),
        ("smix_find", go.clone()),
        ("smix_hide_keyboard", json!({})),
        ("smix_launch_app", app.clone()),
        ("smix_long_press", json!({"target": {"id": "go"}})),
        ("smix_open_url", json!({"url": "https://example.com"})),
        ("smix_press_key", json!({"key": "back"})),
        ("smix_release", json!({})),
        ("smix_screenshot", json!({})),
        ("smix_scroll", json!({"target": {"id": "go"}})),
        ("smix_stop_app", app),
        ("smix_swipe", json!({"direction": "up"})),
        ("smix_tap", go.clone()),
        ("smix_tap_then_screenshot", go),
        ("smix_tree", json!({})),
        (
            "smix_use",
            json!({"udid": udid, "bundleId": "com.example.app"}),
        ),
    ]
}

pub(super) fn asked(machine: &Path) -> String {
    std::fs::read_to_string(machine.join("asked")).unwrap_or_default()
}

/// Every tool is refused for the scope, `smix_release` only unbinds, and adb
/// was asked nothing of `udid`.
fn each_is_refused(server: &mut Server, machine: &Path, udid: &str) {
    let mut refused = 0;
    let others = driving(udid)
        .into_iter()
        .filter(|(name, _)| *name != "smix_release");
    for (id, (name, arguments)) in (2..).zip(others) {
        let (reply, _) = tool(server, id, name, arguments);
        let said = reply["error"]["message"].as_str().unwrap_or_default();
        assert!(
            said.contains("in scope theirs, which somebody holds"),
            "{name}: {reply}"
        );
        refused += 1;
    }
    assert_eq!(refused, 22);
    let said = released(server, 40);
    assert!(said.contains("held no lease on it"), "{said}");
    let asked = asked(machine);
    assert!(!asked.contains(&format!("-s {udid}")), "{asked}");
}

#[test]
fn every_tool_but_the_two_that_reach_no_device_is_in_the_walk() {
    let listed = Server::initialized().listed();
    let mut reaching: Vec<&str> = listed
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .filter(|name| !["smix_devices", "smix_session_state"].contains(name))
        .collect();
    reaching.sort_unstable();
    let walked: Vec<&str> = driving(OURS).into_iter().map(|(name, _)| name).collect();
    assert_eq!(walked, reaching);
}

#[test]
fn a_phone_in_somebody_s_scope_is_reached_by_no_tool() {
    let (mut server, machine) = bound_to("mcp-phone");
    let session = StandIn::called("other-session", machine.path());
    held_by_somebody(machine.path(), PHONE, &session);
    each_is_refused(&mut server, machine.path(), PHONE);
    let leases = LeaseDir::at(machine.path().join("leases"));
    assert_eq!(read(&leases, PHONE).expect("reads"), None);
}

#[test]
fn an_emulator_in_somebody_s_scope_keeps_its_runner_and_its_ledger() {
    let (port, runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    let forwards = format!("{OURS} tcp:{port} tcp:28080\n");
    adb(machine.path(), &forwards);
    let _host_side = brought_up(machine.path(), &leases, port);
    let before = read(&leases, OURS).expect("reads");
    let mut server = serve(machine.path(), Some(OURS), port);
    let session = StandIn::called("other-session", machine.path());
    held_by_somebody(machine.path(), OURS, &session);
    each_is_refused(&mut server, machine.path(), OURS);
    assert_eq!(runner.methods(), Vec::<String>::new());
    assert_eq!(read(&leases, OURS).expect("reads"), before);
}

/// What `smix_release` says of a device in somebody's scope.
fn released(server: &mut Server, id: u32) -> String {
    let (reply, _) = tool(server, id, "smix_release", json!({}));
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["ok"], true, "{reply}");
    assert_eq!(result["structuredContent"]["verified"], false, "{reply}");
    let said = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(said.contains("runner was left as it is"), "{reply}");
    assert!(
        said.contains("in scope theirs, which somebody holds"),
        "{reply}"
    );
    let (state, _) = tool(server, id + 1, "smix_session_state", json!({}));
    assert!(!state.to_string().contains(OURS), "{state}");
    said.to_string()
}

/// What the server wrote once it has let its idle device go.
pub(super) fn once_idle(machine: &Path) -> String {
    let began = Instant::now();
    loop {
        let said = std::fs::read_to_string(machine.join("stderr")).expect("stderr");
        if said.contains("with no command") {
            return said;
        }
        assert!(began.elapsed() < Duration::from_secs(60), "{said}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Who put the runner's row in the ledger the session holds.
#[derive(Clone, Copy, Debug)]
enum Recorded {
    /// `smix runner up`, which has exited.
    BySomebodyGone,
    /// The server itself, as `smix_use` does.
    ByTheServer,
}

/// A session drove the device, then somebody acquired its scope and `leave`
/// has the session let the device go. Nothing reaches the device, the runner
/// keeps its row, and nobody is kept off by this server.
fn hands_the_lease_on(recorded: Recorded, limit: &str, leave: fn(&mut Server, &Path) -> String) {
    let (port, _runner, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    let forwards = format!("{OURS} tcp:{port} tcp:28080\n");
    adb(machine.path(), &forwards);
    let _host_side = brought_up(machine.path(), &leases, port);
    let mut server = serve_idling(machine.path(), Some(OURS), port, limit);
    match recorded {
        Recorded::BySomebodyGone => {}
        Recorded::ByTheServer => {
            let server = smix_lease::holder::identify_checked(server.pid())
                .expect("the process table answers")
                .expect("the server runs");
            set_holder(&leases, OURS, server).expect("the holder");
        }
    }
    tool(&mut server, 2, "smix_tree", json!({}));
    let lease = || read(&leases, OURS).expect("reads").expect("a ledger");
    assert_eq!(lease().holder.pid, server.pid());
    let resources = lease().resources;
    let session = StandIn::called("other-session", machine.path());
    held_by_somebody(machine.path(), OURS, &session);

    let said = leave(&mut server, machine.path());
    assert!(
        said.contains("lease on it was given back"),
        "{recorded:?}: {said}"
    );
    let asked = asked(machine.path());
    for touches in ["force-stop", "forward --remove"] {
        assert!(!asked.contains(touches), "{recorded:?}: {asked}");
    }
    let kept = std::fs::read_to_string(machine.path().join("forwards")).expect("forwards");
    assert_eq!(kept, forwards);
    assert_ne!(lease().holder.pid, server.pid(), "{recorded:?}");
    assert_eq!(lease().resources, resources, "{recorded:?}");
    let foreign = smix_lease::holder::foreign_holder(&leases, OURS);
    assert_eq!(foreign, Ok(None), "{recorded:?}");
    let facts = collect_facts(&leases, OURS).expect("the facts");
    let next = smix_lease::assess(&facts);
    assert_eq!(next, smix_lease::Admission::Adoptable, "{recorded:?}");
}

#[test]
fn a_release_in_somebody_s_scope_gives_the_lease_back_and_leaves_the_runner() {
    for recorded in [Recorded::BySomebodyGone, Recorded::ByTheServer] {
        hands_the_lease_on(recorded, "off", |server, _| released(server, 3));
    }
}

#[test]
fn an_idle_device_in_somebody_s_scope_is_unbound_and_its_lease_given_back() {
    for recorded in [Recorded::BySomebodyGone, Recorded::ByTheServer] {
        hands_the_lease_on(recorded, "8s", |_, machine| {
            let said = once_idle(machine);
            assert!(
                said.contains(&format!("{OURS} was unbound after")),
                "{said}"
            );
            assert!(said.contains("in scope theirs, which somebody holds"));
            said
        });
    }
}

/// A scope can keep a session off a device with nobody holding it.
#[test]
fn an_idle_device_in_a_scope_nobody_holds_is_not_said_to_be_somebody_s() {
    let (port, _runner, machine, _leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    ScopeDir::at(machine.path().join("scopes"))
        .update("theirs", |scope| {
            scope.devices = vec![OURS.to_string()];
            scope.require_holder = true;
        })
        .expect("the scope");
    let _server = serve_idling(machine.path(), Some(OURS), port, "1s");
    let said = once_idle(machine.path());
    assert!(said.contains("A scope keeps this session off it"), "{said}");
    assert!(said.contains("and nobody does"), "{said}");
    assert!(!said.contains("scope somebody holds"), "{said}");
}
