//! What `--json` prints is one object on every path a script can reach.
//!
//! `lease history --json` compiled while handing a list to the printer and
//! died when run; a flow that never reached a step printed nothing, so a
//! batch of three could answer with two objects and no way to tell which
//! flow was missing.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use smix_lease::store::LeaseDir;
use smix_lease::vanish::{self, Vanished};

pub(super) fn object(out: &std::process::Output, what: &str) -> serde_json::Value {
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("`{what}` did not print one JSON value ({e}): {}", text(out)));
    assert!(said.is_object(), "`{what}` printed no object: {said}");
    said
}

fn departure() -> Vanished {
    Vanished {
        noticed_at: "2026-12-09T10:00:00Z".into(),
        device_id: "emulator-5998".into(),
        avd: Some("made-up-avd".into()),
        slot_now: None,
        holder: smix_lease::ProcIdentity {
            pid: 4_000_000,
            started_at: "Wed Dec  9 09:00:00 2026".into(),
            cmd: "smix sim boot --device made-up-avd".into(),
        },
        holder_alive: false,
        acquired_at: "2026-12-09T09:00:00Z".into(),
        last_heartbeat: "2026-12-09T09:30:00Z".into(),
        booted_by_smix: true,
        console_log: None,
        console_tail: Vec::new(),
        noticed_by: "smix status".into(),
    }
}

#[test]
fn lease_history_prints_its_departures_in_an_object() {
    let m = machine("json-lease-history");
    let ask = || {
        let out = smix(&m, &["lease", "history", "--json"])
            .output()
            .expect("smix runs");
        assert!(out.status.success(), "{}", text(&out));
        object(&out, "smix lease history --json")
    };
    let empty = ask();
    assert_eq!(
        empty,
        serde_json::json!({ "ok": true, "departures": [] }),
        "a machine nothing has left"
    );

    let kept = departure();
    let leases = LeaseDir::at(m.join("leases"));
    assert!(vanish::record(&leases, &kept).expect("the machine dir is writable"));
    let one = ask();
    assert_eq!(one["ok"], true, "{one}");
    let rows = one["departures"]
        .as_array()
        .unwrap_or_else(|| panic!("no `departures` array: {one}"));
    assert_eq!(rows.len(), 1, "{one}");
    assert_eq!(rows[0]["deviceId"], kept.device_id.as_str(), "{one}");
    assert_eq!(rows[0]["avd"], "made-up-avd", "{one}");
    assert_eq!(rows[0]["bootedBySmix"], true, "{one}");
    assert_eq!(rows[0]["consoleLog"], serde_json::Value::Null, "{one}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// Each line of `out`'s stdout as an object; a line that is not one fails.
fn objects(out: &std::process::Output, what: &str) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| {
            let said: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
                panic!("`{what}` printed a line that is not JSON ({e}): {line}")
            });
            assert!(said.is_object(), "`{what}` printed no object: {line}");
            said
        })
        .collect()
}

fn a_port_nobody_listens_on() -> String {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local addr")
        .port()
        .to_string()
}

fn flow(dir: &std::path::Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("the temp dir is writable");
    path.to_str().expect("a temp path is UTF-8").to_string()
}

const A_FLOW: &str = "appId: com.example.app\n---\n- tapOn: \"x\"\n";

/// The reports of `said`, checked to be one per flow of `asked` and each a
/// failure that says why.
fn one_failure_for_each(said: &[serde_json::Value], asked: &[&str]) {
    let mut named: Vec<&str> = said
        .iter()
        .map(|r| {
            assert_eq!(r["ok"], false, "{r}");
            assert_eq!(r["runOutcome"], "failure", "{r}");
            assert!(
                r["error"].as_str().is_some_and(|e| !e.is_empty()),
                "a flow that did not run does not say why: {r}"
            );
            r["flow"]
                .as_str()
                .unwrap_or_else(|| panic!("a report that names no flow: {r}"))
        })
        .collect();
    named.sort_unstable();
    let mut asked = asked.to_vec();
    asked.sort_unstable();
    assert_eq!(named, asked, "one report for each flow asked for");
}

#[test]
fn a_batch_answers_for_every_flow_even_one_that_does_not_parse() {
    let m = machine("json-run-batch");
    let a = flow(&m, "a.yaml", A_FLOW);
    let broken = flow(&m, "broken.yaml", "appId: [unclosed\n---\n- tapOn\n");
    let c = flow(&m, "c.yaml", A_FLOW);
    let nobody = a_port_nobody_listens_on();
    let out = smix(
        &m,
        &[
            "run",
            &a,
            &broken,
            &c,
            "--json",
            "--platform",
            "android",
            "--runner-port",
            &nobody,
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    // the worst of: no runner answering (6), a flow that does not parse (4)
    assert_eq!(out.status.code(), Some(6), "{}", text(&out));
    let said = objects(&out, "smix run a broken c --json");
    assert_eq!(said.len(), 3, "{}", text(&out));
    one_failure_for_each(&said, &[&a, &broken, &c]);
    let parse = said
        .iter()
        .find(|r| r["flow"] == broken.as_str())
        .expect("counted above");
    assert!(
        parse["error"]
            .as_str()
            .is_some_and(|e| e.starts_with("parse ")),
        "{parse}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// Two devices, two flows, no runner on either: each child answers for its
/// flow and the parent adds no object of its own.
#[test]
fn a_parallel_run_prints_one_object_a_flow_and_none_for_itself() {
    let m = machine("json-run-parallel");
    let a = flow(&m, "a.yaml", A_FLOW);
    let b = flow(&m, "b.yaml", A_FLOW);
    let out = smix(
        &m,
        &[
            "run",
            &a,
            &b,
            "--json",
            "--parallel",
            "2",
            "--device",
            "FAKE-UDID-1",
            "--also-device",
            "FAKE-UDID-2",
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .current_dir(&m)
    .output()
    .expect("smix runs");
    assert!(!out.status.success(), "{}", text(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("smix run --parallel: sim FAKE-UDID-1")
            && err.contains("smix run --parallel: sim FAKE-UDID-2"),
        "both shards are dispatched: {err}"
    );
    let said = objects(&out, "smix run a b --json --parallel 2");
    assert_eq!(said.len(), 2, "{}", text(&out));
    one_failure_for_each(&said, &[&a, &b]);
    std::fs::remove_dir_all(&m).unwrap();
}

/// Each child would print an XML document of its own; the combination is
/// refused by name before any child starts.
#[test]
fn a_parallel_run_with_junit_is_refused_by_name() {
    let m = machine("junit-run-parallel");
    let a = flow(&m, "a.yaml", A_FLOW);
    let b = flow(&m, "b.yaml", A_FLOW);
    let out = smix(
        &m,
        &[
            "run",
            &a,
            &b,
            "--junit",
            "--parallel",
            "2",
            "--device",
            "FAKE-UDID-1",
            "--also-device",
            "FAKE-UDID-2",
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .current_dir(&m)
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("smix run --parallel --junit") && err.contains("--json"),
        "the refusal does not name the two flags and the way out: {err}"
    );
    assert!(
        !err.contains("smix run --parallel: sim"),
        "a shard was dispatched: {err}"
    );
    assert!(out.stdout.is_empty(), "{}", text(&out));
    std::fs::remove_dir_all(&m).unwrap();
}

/// A machine that names a boot lock runs the boot a second time under it.
/// The boot under the lock prints the object; the one that started it
/// hands that on and adds none.
#[test]
fn a_boot_under_the_machines_lock_prints_one_object() {
    use super::every_command_answers_in_json::{EMULATOR, executable, host_tools};
    let m = machine("json-boot-lock");
    let (path, sdk) = host_tools(&m);
    // stands in for the lock command and the boot it runs
    let lock = m.join("lock");
    executable(
        &lock,
        "#!/bin/sh\necho '{\"ok\":true,\"verb\":\"sim boot\"}'\n",
    );
    let out = smix(&m, &["sim", "boot", "--device", EMULATOR, "--json"])
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_BOOT_LOCKED")
        .env_remove("SMIX_DEVICE_HOLD")
        .env("SMIX_BOOT_LOCK", &lock)
        .current_dir(&m)
        .output()
        .expect("smix runs");
    assert!(out.status.success(), "{}", text(&out));
    let said = objects(&out, "smix sim boot --json under SMIX_BOOT_LOCK");
    assert_eq!(
        said,
        [serde_json::json!({ "ok": true, "verb": "sim boot" })],
        "{}",
        text(&out)
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// Without `--in-place` the migrated flow is what the command is for, and
/// `--json` leaves stdout to the object: the text is a field of it.
#[test]
fn migrate_puts_the_migrated_flow_in_its_object() {
    let m = machine("json-migrate");
    let clean = flow(&m, "clean.yaml", "appId: com.t\n---\n- tapOn: OK\n- back\n");
    let odd = flow(
        &m,
        "odd.yaml",
        "appId: com.t\n---\n- tapOn:\n    id: a\n    zzNotAKey: 1\n",
    );
    for (path, warned) in [(&clean, 0), (&odd, 2)] {
        let as_text = smix(&m, &["migrate", path]).output().expect("smix runs");
        assert!(as_text.status.success(), "{}", text(&as_text));
        let migrated = String::from_utf8_lossy(&as_text.stdout).into_owned();
        assert!(migrated.contains("appId: com.t"), "{migrated}");

        let out = smix(&m, &["migrate", path, "--json"])
            .output()
            .expect("smix runs");
        assert!(out.status.success(), "{}", text(&out));
        let said = object(&out, "smix migrate --json");
        assert_eq!(said["ok"], true, "{said}");
        assert_eq!(said["migrated"], migrated.as_str(), "{said}");
        let warnings = said["warnings"]
            .as_array()
            .unwrap_or_else(|| panic!("no `warnings` array: {said}"));
        assert_eq!(warnings.len(), warned, "{said}");
        // each is a line the command also says on stderr
        let err = String::from_utf8_lossy(&out.stderr);
        for line in warnings {
            let line = line.as_str().expect("a warning is text");
            assert!(err.contains(line), "{line} is not on stderr: {err}");
        }
    }
    std::fs::remove_dir_all(&m).unwrap();
}

/// What a runner's lifecycle says as it goes is said by another crate, on
/// stdout; with `--json` those lines go to stderr and stdout is the object.
#[test]
fn a_runner_command_keeps_its_progress_lines_off_stdout() {
    let m = machine("json-runner-down");
    std::fs::create_dir(m.join(".smix")).expect("the temp dir is writable");
    let port = a_port_nobody_listens_on();
    let closed = format!("runner down: port {port} closed");
    let down = |json: &[&str]| {
        let mut args = vec![
            "runner",
            "down",
            "--runner-port",
            &port,
            "--include-unrecorded",
        ];
        args.extend(json);
        smix(&m, &args)
            .env("HOME", &m)
            .env_remove("SMIX_RUNNER_PORT")
            .env_remove("SMIX_DEVICE")
            .current_dir(&m)
            .output()
            .expect("smix runs")
    };
    // without --json the line is on stdout, where scripts match it
    let as_text = down(&[]);
    assert!(as_text.status.success(), "{}", text(&as_text));
    assert!(
        String::from_utf8_lossy(&as_text.stdout).contains(&closed),
        "{}",
        text(&as_text)
    );

    let out = down(&["--json"]);
    assert!(out.status.success(), "{}", text(&out));
    let said = object(&out, "smix runner down --json");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verb"], "runner down", "{said}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&closed),
        "the line is said on stderr instead: {}",
        text(&out)
    );
    std::fs::remove_dir_all(&m).unwrap();
}
