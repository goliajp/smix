//! `runner cycle`, `runner uninstall` and `capsule down`, with a runner
//! or a capsule there to act on.
//!
//! Each was only run where it finds nothing: no runner on the port, no
//! package on the device, no capsule recorded. Here a stand-in runner
//! answers on a port this test bound, a stand-in `adb` has the runner's
//! package, and a capsule is recorded in a workspace of the test's own.
//! Nothing is signalled, and every identifier is of a made-up shape.

use super::a_device_change_is_read_back::{Host, OFFLINE, listed, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_push_or_an_opened_notification_is_read_back::said;
use super::a_scope_is_taken_in_turn::{smix, text};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::EMULATOR;
use super::host_state_is_read_back::{
    a_process_that_has_ended, a_workspace, result_with, verified,
};
use serde_json::json;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const CYCLED: &str = "0E0E0E0E-1111-2222-3333-444444444444";
const RUNNER_PACKAGE: &str = "dev.smix.runner.test";

/// A runner that answers every request with a 200 and closes the
/// connection, as the one on a simulator does: the cycle reads its answer
/// to the end. Returns its port and the request lines it was sent.
pub(super) fn a_runner_that_hangs_up() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    let port = listener.local_addr().expect("addr").port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("a connection");
            let mut line = String::new();
            BufReader::new(&stream)
                .read_line(&mut line)
                .expect("a request line");
            let request = line.trim_end().trim_end_matches(" HTTP/1.1").to_string();
            log.lock().expect("the request log").push(request);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
                .expect("answer");
        }
    });
    (port, asked)
}

/// A runner that answers `/soft-cycle` restarts inside the process the
/// ledger already names, which leaves nothing the host can read: the
/// result says so, with the process it found before and after.
#[test]
fn a_runner_cycled_in_place_cannot_be_told_from_one_that_was_not() {
    let (m, _) = a_workspace("host-cycle");
    let (port, asked) = a_runner_that_hangs_up();
    let leases = LeaseDir::at(m.join("leases"));
    let launcher = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        CYCLED,
        Resource::Runner {
            port,
            proc: launcher.clone(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, CYCLED, launcher.clone()).expect("name its holder");

    let port_text = port.to_string();
    let mut c = smix(&m, &["runner", "cycle", "--runner-port", &port_text]);
    c.env("HOME", &m).current_dir(&m);
    let said = result_with(c, "runner cycle", &[]);
    let asked = asked.lock().expect("the request log").clone();
    assert_eq!(
        asked.iter().filter(|a| *a == "POST /soft-cycle").count(),
        1,
        "{asked:?}"
    );
    assert_eq!(
        said["device"],
        json!({ "id": CYCLED, "kind": "simulator" }),
        "{said}"
    );
    let process = json!({ "pid": launcher.pid, "startedAt": launcher.started_at });
    assert_eq!(said["before"], process, "{said}");
    assert_eq!(
        said["after"],
        json!({
            "port": port, "recorded": true, "answers": true,
            "pid": launcher.pid, "startedAt": launcher.started_at,
        }),
        "{said}"
    );
    read_back(&said, Err("the same runner process as before the cycle"));
    std::fs::remove_dir_all(&m).unwrap();
}

/// The runner's package is asked for again after it was removed, and a
/// device that still lists it, or does not answer, is what the result says.
#[test]
fn an_uninstalled_runner_is_read_back_from_the_package_list() {
    let still = format!("echo 'package:{RUNNER_PACKAGE}'; exit 0");
    let cases = [
        ("exit 0", Ok(()), Some(false)),
        (still.as_str(), Err("is still listed"), Some(true)),
        (OFFLINE, Err("device offline"), None),
    ];
    let mut read = 0;
    for (listed_afterwards, want, installed) in cases {
        let host = Host::new("runner-uninstall");
        std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
        let removed = host.at("removed");
        host.adb(&format!(
            "{}\n\
             *pm\\ list\\ packages*) if [ -e '{removed}' ]; then {listed_afterwards}; fi; \
             echo 'package:{RUNNER_PACKAGE}'; exit 0;;\n\
             *\\ uninstall\\ *) touch '{removed}'; echo Success; exit 0;;",
            listed()
        ));
        let said = said(&host, &["runner", "uninstall", "--device", EMULATOR]);
        assert_eq!(said["verb"], "runner uninstall", "{said}");
        assert_eq!(
            said["device"],
            json!({ "id": EMULATOR, "kind": "emulator" }),
            "{said}"
        );
        let asked = host.asked();
        let uninstalls: Vec<usize> = (0..asked.len())
            .filter(|i| asked[*i].ends_with(&format!(" uninstall {RUNNER_PACKAGE}")))
            .collect();
        assert_eq!(uninstalls.len(), 1, "{asked:?}");
        let listed_last = asked.iter().rposition(|l| l.contains("pm list packages"));
        assert!(
            listed_last.is_some_and(|at| at > uninstalls[0]),
            "the package list was not read after the uninstall: {asked:?}"
        );
        read_back(&said, want);
        match installed {
            Some(installed) => {
                assert_eq!(said["after"], json!({ "installed": installed }), "{said}");
            }
            None => assert!(said["after"].is_null(), "{said}"),
        }
        read += 1;
    }
    assert_eq!(read, 3);
}

/// A capsule recorded for the simulator, its runner on `port`, written
/// the way `capsule up` writes it.
pub(super) fn a_capsule(host: &Host, port: u16) {
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
    let store = smix_store::Store::open(&host.dir.path().join(".smix")).expect("open the store");
    store
        .capsules()
        .put_json(
            SIMULATOR,
            &json!({
                "mode": "hard", "udid": SIMULATOR, "started_at": "2026-12-09T10:00:00+00:00",
                "runner_port": port, "capture_endpoint": "http://127.0.0.1:9",
                "window_was_on_screen": false, "no_capture": true,
            }),
        )
        .expect("write the capsule's record");
    store.sync().expect("persist the capsule's record");
}

/// A capsule taken down is looked for again in the workspace's records,
/// and its runner's port is asked.
#[test]
fn a_capsule_taken_down_is_read_back_from_its_record_and_its_port() {
    let device = json!({ "id": SIMULATOR, "kind": "simulator" });
    let down = ["capsule", "down", "--device", SIMULATOR];
    let host = Host::new("capsule-down");
    host.xcrun(&simulator(&host));
    let (_, free) = a_workspace("capsule-down-port");
    a_capsule(&host, free.port());
    let said_free = said(&host, &down);
    assert_eq!(said_free["verb"], "capsule down", "{said_free}");
    assert_eq!(said_free["device"], device, "{said_free}");
    verified(&said_free);
    assert_eq!(
        said_free["after"],
        json!({ "active": false, "runnerPort": free, "answers": false }),
        "{said_free}"
    );
    assert_eq!(said_free.get("oldRecord"), None, "{said_free}");
    // nobody recorded that smix booted it, so it is not shut down
    let asked = host.asked_xcrun();
    assert_eq!(
        asked
            .iter()
            .filter(|l| l.starts_with("simctl shutdown"))
            .count(),
        0,
        "{asked:?}"
    );
}

/// The file an smix before the store kept a capsule in, naming `port`.
pub(super) fn an_old_record(host: &Host, port: u16) -> std::path::PathBuf {
    let record = host
        .dir
        .path()
        .join(".smix/capsule")
        .join(format!("{SIMULATOR}.state.json"));
    std::fs::create_dir_all(record.parent().expect("a parent")).expect("the temp dir is writable");
    std::fs::write(
        &record,
        json!({
            "mode": "hard", "udid": SIMULATOR, "started_at": "2026-07-01T10:00:00+00:00",
            "runner_port": port, "capture_endpoint": "http://127.0.0.1:9",
            "window_was_on_screen": false, "no_capture": true,
        })
        .to_string(),
    )
    .expect("the temp dir is writable");
    record
}

/// What `capsule down --json` says beside an old record: exit 0, and a
/// result with one field of the command's own, `oldRecord`, which names
/// the file that is on disk.
fn said_beside(host: &Host, record: &std::path::Path) -> serde_json::Value {
    let line = ["capsule", "down", "--device", SIMULATOR, "--json"];
    let out = host
        .command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix capsule down");
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "after",
            "before",
            "device",
            "ok",
            "oldRecord",
            "readOutcome",
            "verb",
            "verified",
            "why"
        ],
        "{said}"
    );
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["readOutcome"], "matched", "{said}");
    let named = said["oldRecord"]
        .as_str()
        .unwrap_or_else(|| panic!("oldRecord is not a path: {said}"));
    assert_eq!(
        std::fs::canonicalize(named).expect("the file the result names"),
        std::fs::canonicalize(record).expect("the old record"),
        "{said}"
    );
    said
}

/// A file under `.smix/capsule/` is what an smix before the store wrote.
/// It is not a capsule that is up: `capsule down` says no capsule is
/// active however often it runs, names the file, and leaves it as it is.
#[test]
fn an_old_capsule_file_is_named_and_is_not_an_active_capsule() {
    let down = ["capsule", "down", "--device", SIMULATOR];
    let host = Host::new("capsule-down-file");
    host.xcrun(&simulator(&host));
    let (_, free) = a_workspace("capsule-down-file-port");
    let record = an_old_record(&host, free.port());
    let written = std::fs::read(&record).expect("the old record");
    let mut downs = 0;
    for _ in 0..2 {
        let said = said_beside(&host, &record);
        assert_eq!(
            said["after"],
            json!({ "active": false, "runnerPort": free, "answers": false }),
            "an old file was read as an active capsule: {said}"
        );
        verified(&said);
        assert_eq!(
            std::fs::read(&record).ok().as_ref(),
            Some(&written),
            "{record:?} was deleted or rewritten"
        );
        downs += 1;
    }
    assert_eq!(downs, 2);

    let out = host
        .command(&down)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let line = text(&out);
    assert_eq!(out.status.code(), Some(0), "{line}");
    for part in [
        &format!(".smix/capsule/{SIMULATOR}.state.json"),
        "this version neither writes nor deletes it",
        "delete the file",
    ] {
        assert!(line.contains(part), "{part:?} missing from: {line}");
    }
}

/// The port an old record names is asked, and nothing else is done on the
/// file's word: a runner answering there is reported, not stopped.
#[test]
fn a_runner_on_the_port_an_old_capsule_file_names_is_asked_and_left_running() {
    let host = Host::new("capsule-down-file-runner");
    host.xcrun(&simulator(&host));
    let (port, asked) = a_runner_that_hangs_up();
    let record = an_old_record(&host, port);
    let out = host
        .command(&["capsule", "down", "--device", SIMULATOR, "--json"])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    // what a runner still answering after a down is everywhere: not done
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix capsule down");
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["after"],
        json!({ "active": false, "runnerPort": port, "answers": true }),
        "{said}"
    );
    let why = said["why"].as_str().unwrap_or_default();
    for part in [
        format!("port {port} still answers /health"),
        format!(".smix/capsule/{SIMULATOR}.state.json"),
        "nothing is stopped on that file's word".to_owned(),
        format!("smix runner down --runner-port {port} --include-unrecorded"),
    ] {
        assert!(why.contains(&part), "{part:?} missing from: {said}");
    }
    assert_eq!(
        said["oldRecord"]
            .as_str()
            .and_then(|named| std::fs::canonicalize(named).ok()),
        std::fs::canonicalize(&record).ok(),
        "{said}"
    );
    // in text the reason is said once
    let out = host
        .command(&["capsule", "down", "--device", SIMULATOR])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let line = text(&out);
    assert_eq!(
        line.matches(&format!("port {port} still answers /health"))
            .count(),
        1,
        "{line}"
    );
    let asked = asked.lock().expect("the request log").clone();
    assert_eq!(
        asked.iter().filter(|a| *a == "GET /health").count(),
        asked.len(),
        "the runner was sent more than a question: {asked:?}"
    );
    assert!(
        !asked.is_empty(),
        "the port the old record names was not asked"
    );
    let simctl = host.asked_xcrun();
    assert_eq!(
        simctl
            .iter()
            .filter(|l| l.starts_with("simctl shutdown"))
            .count(),
        0,
        "{simctl:?}"
    );
}

/// `capsule down --runner-port`, typed or left to `SMIX_RUNNER_PORT`,
/// beside whatever capsule is recorded.
fn down_given(host: &Host, typed: Option<u16>, environment: Option<u16>) -> std::process::Output {
    let typed = typed.map(|port| port.to_string());
    let mut line = vec!["capsule", "down", "--device", SIMULATOR, "--json"];
    if let Some(port) = &typed {
        line.extend(["--runner-port", port]);
    }
    let mut command = host.command(&line);
    command.env_remove("SMIX_RUNNER_PORT");
    if let Some(port) = environment {
        command.env("SMIX_RUNNER_PORT", port.to_string());
    }
    command.output().expect("smix runs")
}

/// A port typed on the line that is not the one the capsule is recorded
/// on is refused as a value that cannot apply, both ports named, and the
/// capsule is still there for the next `down`. The recorded port typed
/// is taken without a word.
#[test]
fn a_typed_port_that_is_not_the_capsules_is_refused_before_anything_is_stopped() {
    let host = Host::new("capsule-down-typed-port");
    host.xcrun(&simulator(&host));
    let (_, recorded) = a_workspace("capsule-down-typed-port-a");
    let (_, other) = a_workspace("capsule-down-typed-port-b");
    assert_ne!(recorded, other);
    a_capsule(&host, recorded.port());
    let out = down_given(&host, Some(other.port()), None);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert_eq!(object(&out, "smix capsule down")["ok"], false);
    let refusal = String::from_utf8_lossy(&out.stderr).into_owned();
    for part in [
        format!("--runner-port {other} is not the port"),
        format!("which is {recorded}"),
        "nothing was stopped".to_owned(),
    ] {
        assert!(refusal.contains(&part), "{part:?} missing from: {refusal}");
    }
    // the environment's port does not turn a typed one into a note
    let out = down_given(&host, Some(other.port()), Some(recorded.port()));
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let out = down_given(&host, Some(recorded.port()), None);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let said = object(&out, "smix capsule down");
    verified(&said);
    assert_eq!(
        said["after"],
        json!({ "active": false, "runnerPort": recorded, "answers": false }),
        "the refused command took the record with it: {said}"
    );
    assert_eq!(said.get("environmentRunnerPort"), None, "{said}");
}

/// `SMIX_RUNNER_PORT` naming another port does not stop `capsule down`:
/// the recorded port is the one worked on, and the result says which
/// port the environment gave. The same port in the environment says
/// nothing.
#[test]
fn the_environments_port_that_is_not_the_capsules_is_said_and_not_used() {
    let host = Host::new("capsule-down-env-port");
    host.xcrun(&simulator(&host));
    let (_, recorded) = a_workspace("capsule-down-env-port-a");
    let (_, other) = a_workspace("capsule-down-env-port-b");
    assert_ne!(recorded, other);
    let mut downs = 0;
    for (environment, field) in [(&other, json!(other)), (&recorded, json!(null))] {
        a_capsule(&host, recorded.port());
        let out = down_given(&host, None, Some(environment.port()));
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        let said = object(&out, "smix capsule down");
        verified(&said);
        assert_eq!(
            said["after"],
            json!({ "active": false, "runnerPort": recorded, "answers": false }),
            "{said}"
        );
        assert_eq!(
            said.get("environmentRunnerPort")
                .cloned()
                .unwrap_or(json!(null)),
            field,
            "{said}"
        );
        let note = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(
            note.contains(&format!("SMIX_RUNNER_PORT is {other}")),
            *environment == other,
            "{note}"
        );
        downs += 1;
    }
    assert_eq!(downs, 2);
}
