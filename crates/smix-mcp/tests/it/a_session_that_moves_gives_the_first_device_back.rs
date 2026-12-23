//! A session drives one device: when `smix_use` names another, the first one
//! is let go before the second is touched. Its runner is stopped when this
//! session drove it, and the session stays where it is when that fails.
//!
//! Two emulators behind a stand-in adb, each with a runner of the test's own.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::a_release_ends_the_bound_device_s_runner::StandIn;
use super::a_scope_keeps_every_tool_off_its_devices::held_by_somebody;
use super::an_android_device_of_another_session_is_not_taken::{
    OURS, brought_up, brought_up_on, machine, serve,
};
use super::plain_runner::{Answer, Asked, runner, runner_that};
use super::server::Server;
use serde_json::{Value, json};
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource, read, record_boot, set_holder};
use std::path::Path;
use tempfile::TempDir;

const NEXT: &str = "emulator-6602";
const SIMULATOR: &str = "0A000000-0000-4000-8000-0000000006C2";
const APP: &str = "com.example.app";

/// An adb that lists both emulators, keeps the forwards of each, and does not
/// stop a runner while the file `stuck` is there.
fn adb_for_two(machine: &Path) {
    let tools = machine.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    let script = format!(
        "#!/bin/sh\n\
         cd '{dir}'\n\
         echo \"$*\" >> asked\n\
         case \"$*\" in\n\
         version) ;;\n\
         devices*) printf 'List of devices attached\\n{OURS} device\\n{NEXT} device\\n' ;;\n\
         *'forward --list') cat forwards-* 2>/dev/null; true ;;\n\
         *'forward --remove '*) rm -f \"forwards-$2\" ;;\n\
         *'forward tcp:'*) echo \"$2 $4 $5\" > \"forwards-$2\" ;;\n\
         *resolve-activity*) for app; do :; done; echo \"$app/.Main\" ;;\n\
         *'am start'*) printf 'Status: ok\\nTotalTime: 100\\nComplete\\n' ;;\n\
         *force-stop*) if [ -e stuck ]; then echo stuck >&2; exit 1; fi ;;\n\
         *install*) ;;\n\
         *) exit 1 ;;\n\
         esac\n",
        dir = machine.display()
    );
    let adb = tools.join("adb");
    std::fs::write(&adb, script).expect("the stand-in adb");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&adb, runs).expect("runs");
}

/// Two emulators smix booted, each with a runner on a port of its own.
struct Two {
    machine: TempDir,
    leases: LeaseDir,
    ports: [u16; 2],
    second: Asked,
    _runners: [StandIn; 1],
}

fn two() -> Two {
    let (_, _, machine, leases) = machine(env!("CARGO_PKG_VERSION"));
    adb_for_two(machine.path());
    let asked = machine.path().join("asked");
    // it answers nothing once adb was asked to stop it
    let (first, _) = runner_that(move |path, _, _| {
        let asked = std::fs::read_to_string(&asked).unwrap_or_default();
        let health = json!({"ok": true, "runnerVersion": env!("CARGO_PKG_VERSION")}).to_string();
        match path {
            _ if asked.contains("force-stop") => Answer::new("200 OK", "").hangs_up(),
            "/health" => Answer::new("200 OK", health),
            _ => Answer::new("404 Not Found", ""),
        }
    });
    record_boot(&leases, NEXT, true).expect("record the boot");
    let health = json!({"ok": true, "runnerVersion": env!("CARGO_PKG_VERSION")}).to_string();
    let (next, second) = runner(
        &[("/health", Answer::new("200 OK", health))],
        Answer::new("404 Not Found", ""),
    );
    let theirs = brought_up_on(NEXT, machine.path(), &leases, next);
    Two {
        machine,
        leases,
        ports: [first, next],
        second,
        _runners: [theirs],
    }
}

impl Two {
    fn path(&self) -> &Path {
        self.machine.path()
    }

    fn holder(&self, device: &str) -> Option<u32> {
        let lease = read(&self.leases, device).expect("reads");
        lease.map(|l| l.holder.pid)
    }

    /// Whether adb was asked to stop the runner on `device`. Its host side
    /// ends by itself then, which a stand-in's does not.
    fn stopped(&self, device: &str) -> bool {
        let asked = std::fs::read_to_string(self.path().join("asked")).unwrap_or_default();
        let on = format!("-s {device} ");
        asked
            .lines()
            .any(|l| l.contains(&on) && l.contains("force-stop"))
    }

    /// A server that `smix_use` bound to the first emulator, whose runner is
    /// the stand-in given back with it.
    fn bound_to_the_first(&self) -> (Server, StandIn) {
        let first = brought_up(self.path(), &self.leases, self.ports[0]);
        let mut server = serve(self.path(), None, self.ports[0]);
        let reply = use_it(&mut server, 2, OURS, self.ports[0]);
        assert!(reply.get("error").is_none(), "{reply}");
        assert_eq!(self.holder(OURS), Some(server.pid()), "{reply}");
        assert!(!self.stopped(OURS));
        (server, first)
    }
}

fn use_it(server: &mut Server, id: u32, device: &str, port: u16) -> Value {
    let arguments = json!({"udid": device, "port": port, "bundleId": APP});
    tool(server, id, "smix_use", arguments).0
}

fn bound(server: &mut Server) -> String {
    let (state, _) = tool(server, 90, "smix_session_state", json!({}));
    state["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn said(reply: &Value) -> &str {
    reply["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
}

fn refused(reply: &Value) -> &str {
    reply["error"]["message"].as_str().unwrap_or_default()
}

#[test]
fn the_first_device_s_runner_is_stopped_and_its_lease_given_back() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    assert!(
        two.stopped(OURS),
        "the first device's runner still runs: {reply}"
    );
    let lease = read(&two.leases, OURS).expect("reads");
    let rows = lease.iter().flat_map(|l| l.known_resources());
    let runners = rows.filter(|r| matches!(r, Resource::AndroidRunner { .. }));
    assert_eq!(runners.count(), 0, "{lease:?}");
    assert_ne!(two.holder(OURS), Some(server.pid()));
    let first_said = format!("released {OURS} on port {}; driving {NEXT}", two.ports[0]);
    assert!(said(&reply).starts_with(&first_said), "{reply}");
    let released = &reply["result"]["structuredContent"]["released"];
    assert!(released["verified"].is_boolean(), "{reply}");
    assert!(bound(&mut server).contains(NEXT));
    assert_eq!(two.holder(NEXT), Some(server.pid()));
}

#[test]
fn a_first_device_another_session_took_is_only_unbound() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let session = StandIn::called("took-it-over", two.path());
    set_holder(&two.leases, OURS, session.proc.clone()).expect("the holder");
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    let holds = format!(
        "another session holds {OURS} now (pid {})",
        session.proc.pid
    );
    assert!(said(&reply).contains(&holds), "{reply}");
    assert!(!said(&reply).contains("never drove it"), "{reply}");
    assert!(!two.stopped(OURS), "{reply}");
    assert!(
        reply["result"]["structuredContent"]
            .get("released")
            .is_none()
    );
    assert!(bound(&mut server).contains(NEXT));
}

#[test]
fn a_first_device_that_cannot_be_let_go_keeps_the_session() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    std::fs::write(two.path().join("stuck"), "").expect("written");
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    assert!(refused(&reply).contains("was not taken"), "{reply}");
    assert!(refused(&reply).contains(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
    assert_eq!(two.second.methods(), Vec::<String>::new());
    let asked = std::fs::read_to_string(two.path().join("asked")).expect("asked");
    assert!(
        !asked.contains(&format!("-s {NEXT} forward tcp:")),
        "{asked}"
    );
}

#[test]
fn a_release_another_session_refuses_does_not_say_still_bound() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let session = StandIn::called("took-it-over", two.path());
    set_holder(&two.leases, OURS, session.proc.clone()).expect("the holder");
    let (reply, _) = tool(&mut server, 3, "smix_release", json!({}));
    assert!(
        refused(&reply).contains(&session.proc.pid.to_string()),
        "{reply}"
    );
    assert!(
        !refused(&reply).contains("is still bound to this session"),
        "{reply}"
    );
    assert!(!two.stopped(OURS));
}

#[test]
fn a_second_device_somebody_holds_leaves_the_first_alone() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let session = StandIn::called("holds-the-second", two.path());
    set_holder(&two.leases, NEXT, session.proc.clone()).expect("the holder");
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    assert!(
        refused(&reply).contains(&format!("{OURS} stays bound")),
        "{reply}"
    );
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
}

#[test]
fn a_first_device_this_session_never_drove_keeps_its_runner() {
    let two = two();
    let row = serde_json::from_value(json!({
        "deviceName": "mcp-move", "kind": "simulator", "udid": SIMULATOR,
        "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    smix_simctl::registry::SimRegistry::register(&two.path().join("devices"), "mcp-move", row)
        .expect("registered in the test's machine directory");
    let theirs = StandIn::called("xcodebuild", two.path());
    let port = super::bound_runner::a_closed_port();
    let runner = Resource::Runner {
        port,
        proc: theirs.proc.clone(),
        bundle: None,
        log: None,
    };
    add_resource(&two.leases, SIMULATOR, runner).expect("record the runner");
    let exited = StandIn::called("runner-up", two.path());
    set_holder(&two.leases, SIMULATOR, exited.proc.clone()).expect("record the holder");
    drop(exited);
    let mut server = serve(two.path(), Some(SIMULATOR), port);
    let reply = use_it(&mut server, 2, NEXT, two.ports[1]);
    assert!(said(&reply).contains("never drove it"), "{reply}");
    assert!(theirs.runs(), "{reply}");
    assert!(
        reply["result"]["structuredContent"]
            .get("released")
            .is_none()
    );
    assert!(bound(&mut server).contains(NEXT));
}

#[test]
fn a_first_device_under_somebody_s_scope_is_left_as_it_is() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let session = StandIn::called("scope", two.path());
    held_by_somebody(two.path(), OURS, &session);
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    assert!(said(&reply).contains("left as it is"), "{reply}");
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(NEXT));
    assert_ne!(two.holder(OURS), Some(server.pid()));
}
