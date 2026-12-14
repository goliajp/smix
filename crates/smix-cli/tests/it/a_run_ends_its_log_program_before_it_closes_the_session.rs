//! The program `smix run --app-log` reads the app's log from is ended, and
//! waited for, before the run closes its runner session.
//!
//! Its handle used to be dropped when the run returned, which killed the
//! program at no set moment after the session had closed and left it to be
//! reaped later. The simulator here is a stand-in: `xcrun simctl spawn …
//! log stream` writes its pid and becomes `sleep 30`, and the stand-in
//! runner holds its answer to `/session/close` while the test reads the
//! process table for that pid.

use super::a_device_change_is_read_back::Host;
use super::a_push_or_an_opened_notification_is_read_back::once_asked;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::ios_screen;
use super::an_act_is_read_back::{json, ok};
use super::plain_runner::{Answer, runner};
use serde_json::json as value;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CLOSE: &str = "POST /session/close";

/// `ps -o stat= -p <pid>`: empty once the process is gone and reaped, `Z`
/// while it is a zombie, `S` while it still runs.
fn stat(pid: u32) -> String {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn pid_in(file: &Path) -> u32 {
    let began = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text.trim().parse().expect("the pid file holds a pid");
        }
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the log program never started"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_app_log_program_is_gone_when_the_session_is_closed() {
    assert!(
        !stat(std::process::id()).is_empty(),
        "probe blind: no stat for the test's own pid"
    );
    let host = Host::new("app-log-ended-before-close");
    let pid_file = host.dir.path().join("log-stream.pid");
    let staged = host.dir.path().join("log-stream.pid.new");
    host.xcrun(&format!(
        "simctl\\ spawn*log\\ stream*) echo $$ > '{staged}'; mv '{staged}' '{pid}'; exec sleep 30;;\n{}",
        simulator(&host),
        staged = staged.display(),
        pid = pid_file.display(),
    ));
    let registered = host.run(&[
        "sim",
        "register",
        "stand-in",
        "--device",
        SIMULATOR,
        "--kind",
        "simulator",
    ]);
    assert_eq!(
        registered.status.code(),
        Some(0),
        "register: {}",
        text(&registered)
    );

    let health = json(value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") }));
    let session = json(value!({ "sessionId": "S1", "activatedOnce": true }));
    // the screen the flow's step waits for is there only once the log
    // program has started, so the run reaches its end with it running
    let unavailable = Answer::new("503 Service Unavailable", "{}");
    let (port, asked) = runner(
        &[
            ("/health", health),
            ("/session/open", session),
            (
                "/tree",
                ios_screen().before_file_exists(pid_file.clone(), unavailable),
            ),
            ("/find", json(value!({ "ok": true, "found": true }))),
            // under the run's 2 s close timeout
            ("/session/close", ok().held_for(Duration::from_millis(1500))),
        ],
        ok(),
    );
    let at_close: Arc<Mutex<Option<(u32, String)>>> = Arc::default();
    let seen = Arc::clone(&at_close);
    let file = pid_file.clone();
    once_asked(&asked, CLOSE, move || {
        let pid = pid_in(&file);
        *seen.lock().expect("the reading") = Some((pid, stat(pid)));
    });

    let flow = host.at("flow.yaml");
    std::fs::write(
        &flow,
        "appId: jp.example.app\n---\n- assertVisible: { id: btn_go }\n",
    )
    .expect("write the flow");
    let port = port.to_string();
    let out = host
        .command(&[
            "run",
            "--platform",
            "ios",
            "--device",
            "stand-in",
            "--runner-port",
            &port,
            "--app-log",
            &flow,
        ])
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let methods = asked.methods();
    assert!(
        methods.iter().any(|m| m == CLOSE),
        "{methods:?}: {}",
        text(&out)
    );
    let reading = at_close.lock().expect("the reading").clone();
    let Some((pid, at_close)) = reading else {
        panic!(
            "no reading at /session/close: {methods:?}, xcrun {:?}: {}",
            host.asked_xcrun(),
            text(&out)
        );
    };
    assert_eq!(
        at_close,
        "",
        "pid {pid} at /session/close (Z = not reaped, S = still running): {}",
        text(&out)
    );
}
