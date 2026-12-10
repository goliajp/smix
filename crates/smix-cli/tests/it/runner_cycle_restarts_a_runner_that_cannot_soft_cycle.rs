//! `runner cycle` where the runner cannot restart itself: the hard
//! restart stops the recorded runner and starts `xcodebuild` again on the
//! same simulator, port and app.
//!
//! The port is this test's. Until the stand-in `xcodebuild` has started
//! it takes each connection and closes it unanswered, so the soft cycle
//! gets no answer and the teardown finds nothing answering; from then on
//! it answers as a runner of this version. `xcodebuild` and `xcrun` are
//! stand-ins first on `PATH`, the ledger is in a machine directory of the
//! test's own around a process that has ended, and the one process the
//! command starts is stopped by the pid it wrote down.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::every_command_answers_in_json::executable;
use super::host_state_is_read_back::a_process_that_has_ended;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Unanswered until `started` exists, then a runner of this version.
/// Returns the port and the request lines answered.
pub(super) fn a_runner_once_xcodebuild_starts(started: PathBuf) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let health = format!(
        r#"{{"ok":true,"runnerVersion":"{}"}}"#,
        env!("CARGO_PKG_VERSION")
    );
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut sock) = conn else { return };
            if !started.exists() {
                continue;
            }
            let mut scratch = [0u8; 2048];
            let n = sock.read(&mut scratch).unwrap_or(0);
            let asked = String::from_utf8_lossy(&scratch[..n]).into_owned();
            let line = asked.lines().next().unwrap_or("").to_string();
            let body = if line.contains("/health") {
                health.as_str()
            } else {
                "{}"
            };
            log.lock().expect("the request log").push(line);
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (port, asked)
}

/// A stand-in `xcodebuild` in `bin` that writes its arguments and pid
/// down, marks `started`, and waits until `stop` exists (a minute at most).
pub(super) fn an_xcodebuild_that_waits(host: &Host) -> (PathBuf, PathBuf) {
    let started = host.dir.path().join("xcodebuild.started");
    let stop = host.dir.path().join("xcodebuild.stop");
    executable(
        &host.dir.path().join("bin/xcodebuild"),
        &format!(
            "#!/bin/sh\n\
             echo \"$*\" >> \"$0.trace\"\n\
             echo $$ >> \"$0.pids\"\n\
             touch '{started}'\n\
             i=0\n\
             while [ ! -e '{stop}' ] && [ $i -lt 600 ]; do sleep 0.1; i=$((i+1)); done\n",
            started = started.display(),
            stop = stop.display(),
        ),
    );
    (started, stop)
}

/// The pids the stand-in `xcodebuild` wrote down, each then stopped.
pub(super) fn stop_the_xcodebuilds(host: &Host, stop: &std::path::Path) -> Vec<u32> {
    std::fs::write(stop, "").expect("the temp dir is writable");
    let pids: Vec<u32> = std::fs::read_to_string(host.dir.path().join("bin/xcodebuild.pids"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().parse().expect("a pid"))
        .collect();
    for pid in &pids {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
    pids
}

#[test]
fn a_runner_that_cannot_soft_cycle_is_stopped_and_started_again() {
    let host = Host::new("cycle-hard");
    host.xcrun(&simulator(&host));
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
    let project = host.dir.path().join("SmixRunner.xcodeproj");
    std::fs::create_dir_all(&project).expect("a project to name");
    let (started, stop) = an_xcodebuild_that_waits(&host);
    let (port, asked) = a_runner_once_xcodebuild_starts(started);
    let leases = LeaseDir::at(host.machine.join("leases"));
    let ended = a_process_that_has_ended();
    smix_lease::store::record_claim(&leases, SIMULATOR, "a made-up simulator").expect("claim it");
    smix_lease::store::add_resource(
        &leases,
        SIMULATOR,
        Resource::Runner {
            port,
            proc: ended.clone(),
            bundle: Some("dev.fixture".into()),
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, SIMULATOR, ended.clone()).expect("name its holder");

    let port_text = port.to_string();
    let out = host
        .command(&["runner", "cycle", "--runner-port", &port_text, "--json"])
        .env("SMIX_RUNNER_PROJECT", &project)
        .env("SMIX_RUNNER_UP_TIMEOUT_SECS", "30")
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    let pids = stop_the_xcodebuilds(&host, &stop);
    let said = text(&out);

    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(
        pids.len(),
        1,
        "one hard cycle starts one xcodebuild:\n{said}"
    );
    let argv =
        std::fs::read_to_string(host.dir.path().join("bin/xcodebuild.trace")).unwrap_or_default();
    assert!(argv.contains(&format!("id={SIMULATOR}")), "{argv}");
    let runners: Vec<(u16, u32, Option<String>)> = smix_lease::store::read(&leases, SIMULATOR)
        .expect("the ledger reads")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter_map(|r| {
            if let Resource::Runner {
                port, proc, bundle, ..
            } = r
            {
                Some((*port, proc.pid, bundle.clone()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        runners,
        [(port, pids[0], Some("dev.fixture".to_string()))],
        "the ledger does not name the runner started again:\n{said}"
    );
    let result = object(&out, "smix runner cycle --json");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verb"], "runner cycle", "{result}");
    assert_eq!(result["before"]["pid"], ended.pid, "{result}");
    assert_eq!(result["after"]["pid"], pids[0], "{result}");
    assert_eq!(result["after"]["answers"], true, "{result}");
    let asked = asked.lock().expect("the request log").clone();
    assert!(
        asked.iter().any(|a| a.starts_with("GET /health")),
        "the runner started again was never asked: {asked:?}"
    );
}
