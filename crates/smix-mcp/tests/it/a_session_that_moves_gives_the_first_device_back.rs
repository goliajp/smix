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
use super::plain_runner::{Answer, Asked, runner};
use super::server::Server;
use serde_json::{Value, json};
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource, read, record_boot, record_claim, set_holder};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;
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
         *'forward tcp:'*) echo \"$2 $4 $5\" > \"forwards-$2\"\n\
         if [ -e shared ] && [ \"$2\" = {NEXT} ]; then touch forwarding\n\
         while [ ! -e serving ]; do sleep 0.05; done; fi ;;\n\
         *resolve-activity*) for app; do :; done; echo \"$app/.Main\" ;;\n\
         *'am start'*) printf 'Status: ok\\nTotalTime: 100\\nComplete\\n' ;;\n\
         *force-stop*) if [ -e stuck ]; then echo stuck >&2; exit 1; fi; touch stopped\n\
         while [ ! -e refusing ]; do sleep 0.05; done ;;\n\
         *install*) ;;\n\
         *'am instrument'*) sleep 5 ;;\n\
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
    let first = a_runner_until_stopped(machine.path());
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

const HEALTHY: &str = concat!(
    "{\"ok\":true,\"runnerVersion\":\"",
    env!("CARGO_PKG_VERSION"),
    "\"}"
);

/// Answer one request on `listener`, when one is waiting.
fn answer_health(listener: &TcpListener) {
    let Ok((mut client, _)) = listener.accept() else {
        return std::thread::sleep(Duration::from_millis(5));
    };
    client.set_nonblocking(false).expect("blocking");
    let mut request = [0; 1024];
    let read = client.read(&mut request).unwrap_or_default();
    let status = match request[..read].starts_with(b"GET /health") {
        true => format!(
            "200 OK\r\nContent-Length: {}\r\n\r\n{HEALTHY}",
            HEALTHY.len()
        ),
        false => "404 Not Found\r\nContent-Length: 0\r\n\r\n".into(),
    };
    let _ = client.write_all(format!("HTTP/1.1 {status}").as_bytes());
}

/// The first emulator's runner: its port refuses connections once adb was
/// asked to stop it. While the file `shared` is there, the next emulator's
/// runner serves the same port once adb was asked to forward it.
fn a_runner_until_stopped(machine: &Path) -> u16 {
    let bind = |port: u16| {
        let listener = TcpListener::bind(("127.0.0.1", port)).expect("a port");
        listener.set_nonblocking(true).expect("nonblocking");
        listener
    };
    let listener = bind(0);
    let port = listener.local_addr().expect("an address").port();
    let machine = machine.to_path_buf();
    std::thread::spawn(move || {
        let there = |name: &str| machine.join(name).exists();
        while machine.exists() && !there("stopped") {
            answer_health(&listener);
        }
        drop(listener);
        // a test that is over has taken the directory away
        let _ = std::fs::write(machine.join("refusing"), "");
        while machine.exists() && !there("forwarding") {
            std::thread::sleep(Duration::from_millis(5));
        }
        if !machine.exists() {
            return;
        }
        let listener = bind(port);
        std::fs::write(machine.join("serving"), "").expect("written");
        while machine.exists() {
            answer_health(&listener);
        }
    });
    port
}

impl Two {
    fn path(&self) -> &Path {
        self.machine.path()
    }

    fn register_the_simulator(&self) {
        let row = serde_json::from_value(json!({
            "deviceName": "mcp-move", "kind": "simulator", "udid": SIMULATOR,
            "runtime": "", "deviceType": "",
        }))
        .expect("a registry row");
        smix_simctl::registry::SimRegistry::register(&self.path().join("devices"), "mcp-move", row)
            .expect("registered in the test's machine directory");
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
    assert_eq!(released["verified"], true, "{reply}");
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
    assert!(!said(&reply).contains("does not hold"), "{reply}");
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
    two.register_the_simulator();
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
    assert!(said(&reply).contains("does not hold"), "{reply}");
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

/// What the first runner's port answers is read before the next runner is
/// there to answer on it.
#[test]
fn two_devices_on_one_port_are_moved_between() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    std::fs::write(two.path().join("shared"), "").expect("written");
    let port = two.ports[0];
    let _next = brought_up_on(NEXT, two.path(), &two.leases, port);
    let reply = use_it(&mut server, 3, NEXT, port);
    let released = &reply["result"]["structuredContent"]["released"];
    assert_eq!(released["verified"], true, "{reply}");
    assert!(bound(&mut server).contains(NEXT));
}

/// A ledger that does not read is no answer to whose the device is now.
#[test]
fn a_first_device_whose_ledger_does_not_read_keeps_the_session() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    std::fs::write(two.path().join(format!("leases/{OURS}.json")), "{ torn").expect("written");
    let reply = use_it(&mut server, 3, NEXT, two.ports[1]);
    assert!(refused(&reply).contains("is malformed"), "{reply}");
    assert!(bound(&mut server).contains(OURS));
    assert!(!two.stopped(OURS), "{reply}");
    assert_eq!(two.second.methods(), Vec::<String>::new());
}

#[test]
fn a_simulator_somebody_holds_leaves_the_first_alone() {
    let two = two();
    two.register_the_simulator();
    let (mut server, _first) = two.bound_to_the_first();
    let session = StandIn::called("holds-the-simulator", two.path());
    record_claim(&two.leases, SIMULATOR, "a test").expect("a ledger");
    set_holder(&two.leases, SIMULATOR, session.proc.clone()).expect("the holder");
    let reply = use_it(&mut server, 3, SIMULATOR, two.ports[1]);
    let held = format!("{SIMULATOR} is held by pid {}", session.proc.pid);
    assert!(refused(&reply).contains(&held), "{reply}");
    assert!(
        refused(&reply).contains(&format!("{OURS} stays bound")),
        "{reply}"
    );
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
}

/// The port of the next device reaches a third one: said before the first
/// is let go of.
#[test]
fn a_port_that_is_not_free_leaves_the_first_alone() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let port = two.ports[1];
    let third = format!("emulator-6604 tcp:{port} tcp:28080\n");
    std::fs::write(two.path().join("forwards-emulator-6604"), third).expect("written");
    let reply = use_it(&mut server, 3, NEXT, port);
    assert!(refused(&reply).contains("reaches emulator-6604"), "{reply}");
    assert!(
        refused(&reply).contains(&format!("{OURS} stays bound")),
        "{reply}"
    );
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
}

/// The first device's port has gone to a third one since: that its own runner
/// is about to be stopped does not free it.
#[test]
fn a_port_the_first_device_lost_to_a_third_leaves_the_first_alone() {
    let two = two();
    let (mut server, _first) = two.bound_to_the_first();
    let port = two.ports[0];
    let _ = std::fs::remove_file(two.path().join(format!("forwards-{OURS}")));
    let third = format!("emulator-6604 tcp:{port} tcp:28080\n");
    std::fs::write(two.path().join("forwards-emulator-6604"), third).expect("written");
    let reply = use_it(&mut server, 3, NEXT, port);
    assert!(refused(&reply).contains("reaches emulator-6604"), "{reply}");
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
}

/// The same between simulators, whose ports the ledgers tell.
#[test]
fn a_port_another_simulator_s_runner_has_leaves_the_first_alone() {
    let two = two();
    two.register_the_simulator();
    let (mut server, _first) = two.bound_to_the_first();
    let port = two.ports[0];
    let serving = StandIn::called("third-simulator-runner", two.path());
    let row = Resource::Runner {
        port,
        proc: serving.proc.clone(),
        bundle: None,
        log: None,
    };
    let third = "0A000000-0000-4000-8000-0000000006C3";
    add_resource(&two.leases, third, row).expect("a runner");
    let reply = use_it(&mut server, 3, SIMULATOR, port);
    assert!(refused(&reply).contains(third), "{reply}");
    assert!(!two.stopped(OURS), "{reply}");
    assert!(bound(&mut server).contains(OURS));
}
