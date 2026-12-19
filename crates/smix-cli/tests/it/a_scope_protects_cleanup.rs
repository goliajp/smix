//! Housekeeping acts on made-up devices through stand-ins only. A scope
//! held by someone else must protect each device even in a mixed batch.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::a_process_that_has_ended;
use serde_json::{Value, json};
use smix_lease::environment::EnvChange;
use smix_lease::store::{self, LeaseDir};
use smix_lease::{Lease, ProcIdentity, Resource};
use std::process::{Command, Output, Stdio};

mod transport;

const BLOCKED: &str = "emulator-5960";
const FREE: &str = "emulator-5962";
const FRESH: &str = "emulator-5964";
const LIVE: &str = "emulator-5966";
const HOLDER: &str = "scope-cleanup-holder";
const OUTSIDER: &str = "scope-cleanup-outsider";
const OWNER: &str = "scope-cleanup-task";

fn leases(host: &Host) -> LeaseDir {
    LeaseDir::at(host.machine.join("leases"))
}

fn ledger(host: &Host, id: &str) -> Option<Lease> {
    store::read(&leases(host), id).expect("read test ledger")
}

fn booted(host: &Host, id: &str, owner: Option<&str>, heartbeat: Option<&str>) {
    let leases = leases(host);
    store::add_resource(&leases, id, Resource::Booted { by_us: true }).expect("record boot");
    if let Some(owner) = owner {
        smix_lease::owners::note(&leases, id, "booted", owner, "2026-01-01T00:00:00+00:00")
            .expect("record owner");
    }
    store::set_holder(&leases, id, a_process_that_has_ended()).expect("record ended holder");
    if let Some(heartbeat) = heartbeat {
        let mut lease = ledger(host, id).expect("boot ledger exists");
        lease.heartbeat_at = heartbeat.into();
        store::write(&leases, &lease).expect("age the ledger");
    }
}

fn checked(out: &Output, code: i32) {
    assert_eq!(out.status.code(), Some(code), "{}", text(out));
}

fn closes_owed(host: &Host, id: &str, owed: u8) {
    let out = host.run(&["lease", "status", "--device", id]);
    checked(&out, 0);
    let said = text(&out);
    assert!(said.contains(&format!("{owed} close(s) owed")), "{said}");
}

fn run(host: &Host, args: &[&str], holder: &str) -> Output {
    host.command(args)
        .env("SMIX_LEASE_HOLDER", holder)
        .env("SMIX_IDLE_DEVICE_SECS", "900")
        .env_remove("SMIX_OWNER")
        .output()
        .expect("smix runs")
}

fn result(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("expected one JSON object: {e}: {}", text(out)))
}

fn held(host: &Host, id: &str) {
    declare_scope(host, id);
    let args = [
        "lease", "acquire", "--scope", "cleaning", "--holder", HOLDER,
    ];
    checked(&host.run(&args), 0);
}

fn declare_scope(host: &Host, id: &str) {
    let out = host.run(&["lease", "scope", "cleaning", "--device", id]);
    checked(&out, 0);
}

fn scope_reason(said: &str, id: &str) {
    assert!(
        said.contains(id) && said.contains("cleaning") && said.contains(HOLDER),
        "{said}"
    );
}

fn emulators(host: &Host, before_list: &str) {
    host.adb(&format!(
        "version) echo 'Android Debug Bridge version 1.0.41';;\n\
         devices*) {before_list}; echo 'List of devices attached'; \
         for serial in {BLOCKED} {FREE} {FRESH} {LIVE}; do \
           if [ ! -e '{dir}/'\"$serial\"'.off' ]; then printf '%s\\tdevice\\n' \"$serial\"; fi; done;;\n\
         -s\\ emulator-*\\ emu\\ kill) touch '{dir}/'\"$2\"'.off';;\n\
         *) exit 64;;",
        dir = host.dir.path().display(),
    ));
    host.xcrun(
        "simctl\\ list\\ devices*) echo '{\"devices\":{}}';; \
                *) exit 64;;",
    );
}

fn killed(host: &Host) -> Vec<String> {
    host.asked()
        .into_iter()
        .filter(|s| s.ends_with(" emu kill"))
        .collect()
}

fn sim_shutdowns(host: &Host) -> Vec<String> {
    host.asked_xcrun()
        .into_iter()
        .filter(|s| s.starts_with("simctl shutdown "))
        .collect()
}

#[test]
fn orphan_cleanup_leaves_a_scope_and_fresh_or_live_leases_in_a_mixed_batch() {
    let host = Host::new("scope-orphan-batch");
    emulators(&host, ":");
    held(&host, BLOCKED);
    let old = "2026-01-01T00:00:00+00:00";
    for id in [BLOCKED, FREE, LIVE] {
        booted(&host, id, None, Some(old));
    }
    booted(&host, FRESH, None, None);
    store::set_holder(&leases(&host), LIVE, store::identify_self()).expect("record live holder");
    let mut lease = ledger(&host, LIVE).expect("boot ledger exists");
    lease.heartbeat_at = old.into();
    store::write(&leases(&host), &lease).expect("age the live ledger");

    let out = run(&host, &["cleanup", "--orphans", "--json"], OUTSIDER);
    checked(&out, 0);
    scope_reason(&text(&out), BLOCKED);
    let result = result(&out);
    assert_eq!(result["verified"], true, "{result}");
    let after = json!({"devices": 0, "settings": 0});
    assert_eq!(result["after"], after, "{result}");
    assert_eq!(killed(&host), [format!("-s {FREE} emu kill")]);
    let present = [BLOCKED, FREE, FRESH, LIVE].map(|id| ledger(&host, id).is_some());
    assert_eq!(present, [true, false, true, true]);

    let out = run(&host, &["cleanup", "--orphans"], HOLDER);
    checked(&out, 0);
    assert_eq!(
        killed(&host),
        [
            format!("-s {FREE} emu kill"),
            format!("-s {BLOCKED} emu kill")
        ]
    );
    assert!(ledger(&host, BLOCKED).is_none());
}

#[test]
fn boot_of_another_device_leaves_scope_protected_orphans_running() {
    let host = Host::new("scope-before-boot");
    emulators(&host, ":");
    host.xcrun(&simulator(&host));
    held(&host, BLOCKED);
    let old = Some("2026-01-01T00:00:00+00:00");
    booted(&host, BLOCKED, None, old);
    booted(&host, FREE, None, old);

    let out = run(&host, &["sim", "boot", "--device", SIMULATOR], OUTSIDER);
    checked(&out, 0);
    scope_reason(&text(&out), BLOCKED);
    assert_eq!(killed(&host), [format!("-s {FREE} emu kill")]);
    assert!(ledger(&host, BLOCKED).is_some());
    assert!(ledger(&host, FREE).is_none());
    assert!(std::path::Path::new(&host.at("on")).is_file());
}

#[test]
fn owner_cleanup_counts_protected_resources_as_left() {
    let host = Host::new("scope-owner-batch");
    emulators(&host, ":");
    held(&host, BLOCKED);
    for id in [BLOCKED, FREE] {
        booted(&host, id, Some(OWNER), None);
    }

    let args = ["cleanup", "--owner", OWNER, "--json"];
    let out = run(&host, &args, OUTSIDER);
    checked(&out, 0);
    scope_reason(&text(&out), BLOCKED);
    let result = result(&out);
    assert_eq!(result["verified"], true, "{result}");
    let after = json!({"owner": OWNER, "left": 0});
    assert_eq!(result["after"], after, "{result}");
    assert_eq!(killed(&host), [format!("-s {FREE} emu kill")]);
    assert!(ledger(&host, BLOCKED).is_some());
    assert!(ledger(&host, FREE).is_none());

    let out = run(&host, &["cleanup", "--owner", OWNER], OUTSIDER);
    checked(&out, 0);
    assert!(
        text(&out).contains(&format!("{OWNER}: closed 0, left 1, failed 0")),
        "{}",
        text(&out)
    );
    assert_eq!(killed(&host), [format!("-s {FREE} emu kill")]);
}

fn simulator_with_settings(host: &Host, on_restore: &str) {
    host.xcrun(&format!(
        "simctl\\ ui\\ {SIMULATOR}\\ appearance) cat '{appearance}';;\n\
         simctl\\ ui\\ {SIMULATOR}\\ appearance\\ light) echo light > '{appearance}'; {on_restore};;\n\
         simctl\\ shutdown\\ {SIMULATOR}) mv '{on}' '{off}';;\n{}",
        simulator(host),
        appearance = host.at("appearance"),
        on = host.at("on"),
        off = host.at("off"),
    ));
    std::fs::write(host.at("on"), "").expect("boot marker");
    std::fs::write(host.at("appearance"), "dark\n").expect("stand-in appearance");
}

fn changed(host: &Host) {
    let leases = leases(host);
    smix_lease::environment::record(
        &leases,
        SIMULATOR,
        EnvChange {
            setting: "appearance".into(),
            before: "light".into(),
            app: None,
        },
    )
    .expect("record changed setting");
    store::set_holder(&leases, SIMULATOR, a_process_that_has_ended()).expect("record ended holder");
}

#[test]
fn orphan_settings_put_back_and_read_back_respect_the_scope() {
    let host = Host::new("scope-orphan-settings");
    simulator_with_settings(&host, ":");
    held(&host, SIMULATOR);
    changed(&host);

    let args = ["cleanup", "--orphans", "--json"];
    let out = run(&host, &args, OUTSIDER);
    checked(&out, 0);
    let said = result(&out);
    let after = json!({"devices": 0, "settings": 0});
    assert_eq!(said["after"], after, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    let left = said["settingsLeft"].as_array().expect("left settings");
    assert_eq!(left.len(), 1, "{said}");
    assert_eq!(left[0]["reason"], "scope-protected", "{said}");
    assert_eq!(left[0]["device"], SIMULATOR, "{said}");
    let why = left[0]["why"].as_str().expect("scope refusal");
    assert!(why.contains("cleaning") && why.contains(HOLDER), "{why}");
    assert_eq!(
        std::fs::read_to_string(host.at("appearance"))
            .expect("appearance")
            .trim(),
        "dark"
    );
    assert!(ledger(&host, SIMULATOR).is_some());

    let out = run(&host, &args, HOLDER);
    checked(&out, 0);
    assert_eq!(result(&out)["settingsLeft"], json!([]));
    assert_eq!(
        std::fs::read_to_string(host.at("appearance"))
            .expect("appearance")
            .trim(),
        "light"
    );
    assert_eq!(
        host.asked_xcrun()
            .iter()
            .filter(|s| s.ends_with(" appearance light"))
            .count(),
        1
    );
    assert!(ledger(&host, SIMULATOR).is_none());
}

fn take_during_tool_call(host: &Host, id: &str) -> String {
    declare_scope(host, id);
    let exe = super::the_smix_binary::smix();
    let exe = exe.get_program().to_str().expect("path to smix");
    // This uses the same isolated machine directory inherited by the stand-in.
    format!("'{exe}' lease acquire --scope cleaning --holder {HOLDER} >&2 || exit 64")
}

#[test]
fn a_scope_acquired_during_its_first_owner_close_stops_the_remaining_plan() {
    let host = Host::new("scope-owner-during-close");
    let take = take_during_tool_call(&host, SIMULATOR);
    simulator_with_settings(&host, &take);
    booted(&host, SIMULATOR, Some(OWNER), None);
    changed(&host);
    smix_lease::owners::note(
        &leases(&host),
        SIMULATOR,
        "environment",
        OWNER,
        "2026-01-01T00:00:00+00:00",
    )
    .expect("record settings owner");

    let out = run(&host, &["cleanup", "--owner", OWNER], OUTSIDER);
    checked(&out, 0);
    scope_reason(&text(&out), SIMULATOR);
    let calls = host.asked_xcrun();
    assert_eq!(
        calls
            .iter()
            .filter(|s| s.ends_with(" appearance light"))
            .count(),
        1
    );
    assert!(sim_shutdowns(&host).is_empty(), "{calls:?}");
    assert!(ledger(&host, SIMULATOR).is_some_and(|l| {
        l.known_resources()
            .any(|r| matches!(r, Resource::Booted { by_us: true }))
    }));
}

#[test]
fn direct_reconcile_refuses_a_reclaimable_device_then_settles_it_for_the_holder() {
    let host = Host::new("scope-reconcile");
    simulator_with_settings(&host, ":");
    held(&host, SIMULATOR);
    booted(&host, SIMULATOR, None, None);
    let leases = leases(&host);
    let ended = a_process_that_has_ended();
    store::add_resource(
        &leases,
        SIMULATOR,
        Resource::Recording {
            path: host.at("old-recording.mp4"),
            proc: ended.clone(),
        },
    )
    .expect("a recording left by the dead holder");
    store::set_holder(&leases, SIMULATOR, ended).expect("record the dead holder");

    let args = ["lease", "reconcile", "--device", SIMULATOR];
    closes_owed(&host, SIMULATOR, 2);

    let refused = run(&host, &args, OUTSIDER);
    checked(&refused, 7);
    let why = text(&refused);
    assert!(why.contains("cleaning") && why.contains(HOLDER), "{why}");
    let present = ledger(&host, SIMULATOR).expect("scope protected the ledger");
    assert_eq!(present.resources.len(), 2);
    assert!(sim_shutdowns(&host).is_empty());

    let accepted = run(&host, &args, HOLDER);
    checked(&accepted, 0);
    assert_eq!(
        sim_shutdowns(&host),
        [format!("simctl shutdown {SIMULATOR}")]
    );
    assert!(ledger(&host, SIMULATOR).is_none());
}

fn record_runner(leases: &LeaseDir, id: &str, port: u16, proc: ProcIdentity) {
    let resource = Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    };
    store::add_resource(leases, id, resource).expect("record the runner");
}

#[test]
fn reconcile_accounts_for_the_forward_already_removed_with_its_ios_runner() {
    for json in [false, true] {
        reconcile_runner_and_forward(json);
    }
}

fn reconcile_runner_and_forward(json: bool) {
    let host = Host::new("scope-reconcile-runner-forward");
    host.xcrun(&simulator(&host));
    held(&host, SIMULATOR);
    let port = super::nobody_listens::nobody_listens();
    let ended = a_process_that_has_ended();
    let leases = leases(&host);
    record_runner(&leases, SIMULATOR, port.port(), ended.clone());
    let forward = Resource::PortForward {
        local_port: port.port(),
        device_port: port.port(),
        proc: ended.clone(),
    };
    store::add_resource(&leases, SIMULATOR, forward).expect("record the forward");
    store::set_holder(&leases, SIMULATOR, ended).expect("record the dead holder");

    closes_owed(&host, SIMULATOR, 2);
    let mut args = vec!["lease", "reconcile", "--device", SIMULATOR];
    if json {
        args.push("--json");
    }
    let out = run(&host, &args, HOLDER);
    checked(&out, 0);
    if json {
        let said = result(&out);
        let after = json!({"ledger": "free", "owed": 0});
        assert_eq!(said["after"], after, "{said}");
        assert_eq!(said["verified"], true, "{said}");
    } else {
        let said = text(&out);
        assert!(said.contains("settled, ledger cleared"), "{said}");
        assert!(!said.contains("some closes failed"), "{said}");
    }
    assert!(ledger(&host, SIMULATOR).is_none());
}

// red when a reconcile closes the runner on the port its ledger names
// instead of the one its ledger records
#[test]
fn reconcile_closes_its_own_runner_row_and_leaves_another_device_on_the_port() {
    use std::io::Read;
    const OTHER: &str = "5A5A5A5A-0000-4000-8000-0000000051A2";
    let host = Host::new("scope-reconcile-colliding-name");
    let devices =
        [SIMULATOR, OTHER].map(|id| json!({"udid": id, "name": "same phone", "state": "Shutdown"}));
    let list = json!({"devices": {"com.apple.CoreSimulator.SimRuntime.iOS-26-5": devices}});
    host.xcrun(&format!(
        "simctl\\ list\\ devices*) echo '{list}';; *) exit 64;;"
    ));
    for (alias, id) in [("first", SIMULATOR), ("second", OTHER)] {
        checked(&host.run(&["sim", "register", alias, "--device", id]), 0);
    }
    let mut runner = Command::new("perl")
        .args(["-e", "$|=1; print 'r'; alarm 120; <STDIN>", "xcodebuild"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the stand-in xcodebuild");
    runner
        .stdout
        .take()
        .expect("stand-in output")
        .read_exact(&mut [0])
        .expect("the stand-in has begun waiting");
    let proc = smix_lease::holder::identify_checked(runner.id())
        .expect("read the process table")
        .expect("the stand-in process exists");
    assert!(proc.cmd.contains("xcodebuild"), "{proc:?}");

    let port = super::nobody_listens::nobody_listens();
    let book = leases(&host);
    let ended = a_process_that_has_ended();
    record_runner(&book, SIMULATOR, port.port(), ended.clone());
    record_runner(&book, OTHER, port.port(), proc);
    for id in [SIMULATOR, OTHER] {
        store::set_holder(&book, id, ended.clone()).expect("record the dead holder");
    }
    closes_owed(&host, SIMULATOR, 1);
    let out = host.run(&["lease", "reconcile", "--device", SIMULATOR]);
    let was_running = runner.try_wait().expect("check the stand-in process");
    runner.wait().expect("reap the stand-in process");
    let said = text(&out);
    assert!(was_running.is_none(), "{said}");
    checked(&out, 0);
    let closed = format!(
        "runner on port {port}: launcher already exited; its row was dropped, and the port was \
         not asked: {OTHER}'s runner is also recorded on it"
    );
    assert!(said.contains(&closed), "{said}");
    let rows = [SIMULATOR, OTHER].map(|id| ledger(&host, id).map(|l| l.resources.len()));
    assert_eq!(rows, [None, Some(1)]);
    let calls = host.asked_xcrun();
    assert!(!calls.is_empty(), "simctl never listed the stand-ins");
    for call in calls {
        assert!(call.starts_with("simctl list devices"), "{call}");
    }
}
