//! `runner cycle`, `runner uninstall` and `capsule down`, with a runner
//! or a capsule there to act on.
//!
//! Each was only run where it finds nothing: no runner on the port, no
//! package on the device, no capsule recorded. Here a stand-in runner
//! answers on a port this test bound, a stand-in `adb` has the runner's
//! package, and a capsule is recorded in a workspace of the test's own.
//! Nothing is signalled, and every identifier is of a made-up shape.

use super::a_device_change_is_read_back::{Host, OFFLINE, listed, read_back};
use super::a_push_or_an_opened_notification_is_read_back::said;
use super::a_scope_is_taken_in_turn::smix;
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
fn a_runner_that_hangs_up() -> (u16, Arc<Mutex<Vec<String>>>) {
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
fn a_capsule(host: &Host, port: u16) {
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
    a_capsule(&host, free);
    let said_free = said(&host, &down);
    assert_eq!(said_free["verb"], "capsule down", "{said_free}");
    assert_eq!(said_free["device"], device, "{said_free}");
    verified(&said_free);
    assert_eq!(
        said_free["after"],
        json!({ "active": false, "runnerPort": free, "answers": false }),
        "{said_free}"
    );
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

/// A capsule brought up before the records moved into the store is a
/// file under `.smix/capsule/`, and `capsule down` still finds it there:
/// once it is down, the workspace holds no record of it.
#[test]
fn a_capsule_recorded_in_a_file_of_its_own_is_gone_after_its_down() {
    let host = Host::new("capsule-down-file");
    host.xcrun(&simulator(&host));
    let (_, free) = a_workspace("capsule-down-file-port");
    let record = host
        .dir
        .path()
        .join(".smix/capsule")
        .join(format!("{SIMULATOR}.state.json"));
    std::fs::create_dir_all(record.parent().expect("a parent")).expect("the temp dir is writable");
    std::fs::write(
        &record,
        json!({
            "mode": "hard", "udid": SIMULATOR, "started_at": "2026-12-09T10:00:00+00:00",
            "runner_port": free, "capture_endpoint": "http://127.0.0.1:9",
            "window_was_on_screen": false, "no_capture": true,
        })
        .to_string(),
    )
    .expect("the temp dir is writable");
    let said = said(&host, &["capsule", "down", "--device", SIMULATOR]);
    assert_eq!(
        said["after"],
        json!({ "active": false, "runnerPort": free, "answers": false }),
        "the capsule was taken down and its record is still read: {said}"
    );
    verified(&said);
    assert!(!record.exists(), "{record:?} outlived the capsule's down");
}
