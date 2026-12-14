//! A `runner up` on Android that fails after its runner answered says in
//! its result what it left running: nothing, or the device, the host port
//! and the recorded pid.
//!
//! The command runs whole, against a stand-in `adb` that knows one
//! made-up emulator and a port of this test that answers as a runner
//! seeing no application window. The ledger is a directory of the test's
//! own and no device is asked anything.
#![cfg(unix)]

use super::a_scope_is_taken_in_turn::{smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use serde_json::{Value, json};
use smix_lease::Resource;
use smix_lease::store::{self, LeaseDir};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// A 200 on `/health`, one focused system dialog on `/windows`, from the
/// moment the stand-in `am instrument` has started.
fn answer_as_a_runner_seeing_no_app(listener: std::net::TcpListener, started: PathBuf) {
    let windows = r#"{"ok":true,"windows":[{"package":"com.example.dialog","type":2,"rootReadable":true,"focused":true}]}"#;
    for conn in listener.incoming() {
        let Ok(mut sock) = conn else { return };
        let mut scratch = [0u8; 2048];
        let n = sock.read(&mut scratch).unwrap_or(0);
        let asked = String::from_utf8_lossy(&scratch[..n]);
        let line = asked.lines().next().unwrap_or("");
        let (status, body) = if !started.exists() {
            (503, r#"{"ok":false}"#)
        } else if line.contains("/health") {
            (200, r#"{"ok":true}"#)
        } else if line.contains("/windows") {
            (200, windows)
        } else {
            (404, r#"{"ok":false}"#)
        };
        let _ = write!(
            sock,
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
}

pub(super) struct Ended {
    pub(super) result: Value,
    pub(super) said: String,
    port: u16,
    /// The pid of the one `am instrument` the command started.
    pid: u32,
    /// The runner rows the ledger holds after the command: port and pid,
    /// or why the ledger did not read.
    pub(super) rows: Result<Vec<(u16, u32)>, String>,
}

/// Run `runner up --json` in a checkout of its own whose stand-in `adb`
/// does `force_stop` when asked for `am force-stop`.
pub(super) fn a_bring_up_refused_after_it_answered(tag: &str, force_stop: &str) -> Ended {
    let dir = super::scratch::scratch(tag);
    let root: &Path = &dir;
    let apk = root.join("android-runner/app/build/outputs/apk/androidTest/debug");
    std::fs::create_dir_all(&apk).expect("the APK's directory");
    std::fs::write(apk.join("app-debug-androidTest.apk"), "not an apk").expect("an APK to name");
    let tools = root.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("an SDK");
    executable(
        &tools.join("adb"),
        &format!(
            "#!/bin/sh\n\
             echo \"$*\" >> \"$0.trace\"\n\
             case \"$*\" in\n\
             version) echo 'Android Debug Bridge version 1.0.41' ;;\n\
             devices*) printf 'List of devices attached\\n{EMULATOR}\\tdevice\\n' ;;\n\
             *'am instrument'*) echo $$ >> \"$0.pids\"; exec sleep 300 ;;\n\
             *'am force-stop'*)\n{force_stop}\n;;\n\
             *pidof*) exit 1 ;;\n\
             esac\n"
        ),
    );
    let machine = root.join("machine");
    let leases = LeaseDir::at(machine.join("leases"));
    store::record_claim(
        &leases,
        EMULATOR,
        "a made-up emulator behind a stand-in adb",
    )
    .expect("claim it");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let pids = tools.join("adb.pids");
    let started = pids.clone();
    std::thread::spawn(move || answer_as_a_runner_seeing_no_app(listener, started));

    let port_arg = port.to_string();
    let out = smix(
        &machine,
        &[
            "runner",
            "up",
            "--platform",
            "android",
            "--device",
            EMULATOR,
            "--runner-port",
            &port_arg,
            "--json",
        ],
    )
    .env_clear()
    .env(
        "ANDROID_ADB_SERVER_PORT",
        super::the_smix_binary::adb_server(),
    )
    .env("SMIX_MACHINE_DIR", &machine)
    .env("SMIX_WORKSPACE", root)
    .env("HOME", root)
    .env(
        "PATH",
        format!(
            "{}:{}",
            tools.display(),
            super::xcrun_stand_in::system_path()
        ),
    )
    .env("ANDROID_HOME", root.join("sdk"))
    .current_dir(root)
    .output()
    .expect("smix runs");
    let said = text(&out);
    // whatever the command did, the stand-in it started does not outlive
    // the test: stopped by the pid it wrote down
    let started: Vec<u32> = std::fs::read_to_string(&pids)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().parse().expect("a pid"))
        .collect();
    for pid in &started {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
    assert_eq!(
        out.status.code(),
        Some(1),
        "a bring-up whose runner sees no app did not exit 1:\n{said}"
    );
    assert!(
        said.contains("its automation is not usable"),
        "the bring-up did not end at the runner that sees no app:\n{said}"
    );
    let result = super::a_json_answer_is_one_object::object(&out, "smix runner up --json");
    assert_eq!(
        started.len(),
        1,
        "one bring-up starts one `am instrument`:\n{said}"
    );
    let rows = store::read(&leases, EMULATOR)
        .map(|ledger| {
            ledger
                .iter()
                .flat_map(|l| l.known_resources())
                .filter_map(|r| {
                    if let Resource::AndroidRunner { port, proc, .. } = r {
                        Some((*port, proc.pid))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .map_err(|e| e.to_string());
    Ended {
        result,
        said,
        port,
        pid: started[0],
        rows,
    }
}

#[test]
fn a_runner_taken_back_leaves_nothing_and_the_result_says_so() {
    let ended = a_bring_up_refused_after_it_answered("up-taken-back", "exit 0");
    let Ended { result, said, .. } = &ended;
    assert_eq!(result["ok"], false, "{result}\n{said}");
    // the stand-in adb finds no process of system UI: the device's
    assert_eq!(result["cause"], "device", "{result}");
    assert_eq!(result["verb"], "runner up", "{result}");
    assert!(
        result
            .as_object()
            .expect("an object")
            .contains_key("runnerLeft"),
        "the result of a failed bring-up has no `runnerLeft`: {result}"
    );
    assert_eq!(result["runnerLeft"], Value::Null, "{result}\n{said}");
    assert_eq!(
        ended.rows,
        Ok(vec![]),
        "a runner row outlived its runner:\n{said}"
    );
    assert!(
        said.contains(&format!("nothing of it is running on {EMULATOR}")),
        "{said}"
    );
    assert!(
        !said.contains("runner down"),
        "nothing is left to bring down:\n{said}"
    );
}

#[test]
fn a_runner_not_taken_back_is_named_in_the_result_by_device_port_and_pid() {
    let ended =
        a_bring_up_refused_after_it_answered("up-left", "echo 'error: device offline' >&2\nexit 1");
    let Ended {
        result,
        said,
        port,
        pid,
        ..
    } = &ended;
    assert_eq!(result["ok"], false, "{result}\n{said}");
    assert_eq!(
        result["runnerLeft"],
        json!({ "device": EMULATOR, "port": port, "pid": pid }),
        "{result}\n{said}"
    );
    assert_eq!(
        ended.rows,
        Ok(vec![(*port, *pid)]),
        "the row `runner down` finds the runner by:\n{said}"
    );
    assert!(
        said.contains(&format!(
            "Left on {EMULATOR}: the runner behind host port {port}, recorded as pid {pid}"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!("smix runner down --device {EMULATOR}")),
        "{said}"
    );
}
