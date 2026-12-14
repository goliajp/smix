//! `runner up` on Android where it has something to bring up: an APK
//! older than the Kotlin beside it, so gradle is run first, then the
//! runner is installed, forwarded, started and found serving an app.
//!
//! The command runs whole in a checkout of its own. `gradlew` is a
//! stand-in in that checkout's `android-runner/` that writes the APK
//! anew; `adb` is a stand-in that knows one made-up emulator and whose
//! `am instrument` waits; a port of this test answers as a runner that
//! sees an application window. The ledger is a directory of the test's
//! own, and the one process the command starts is stopped by the pid the
//! stand-in wrote down.
#![cfg(unix)]

use super::a_scope_is_taken_in_turn::{smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use smix_lease::Resource;
use smix_lease::store::{self, LeaseDir};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const APK: &str =
    "android-runner/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk";

/// A 200 on `/health` and one readable application window on
/// `/windows`, from the moment the stand-in `am instrument` has started.
fn answer_as_a_runner_seeing_an_app(listener: std::net::TcpListener, started: PathBuf) {
    let windows = r#"{"ok":true,"windows":[{"package":"com.example.app","type":1,"rootReadable":true,"focused":true}]}"#;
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

/// An APK an hour older than the one Kotlin file beside it, and a
/// `gradlew` that writes the APK again and says what it was asked.
fn a_checkout_whose_apk_is_older_than_its_sources(root: &Path) -> PathBuf {
    let tree = root.join("android-runner");
    let apk = root.join(APK);
    std::fs::create_dir_all(apk.parent().expect("a directory")).expect("the APK's directory");
    std::fs::write(&apk, "an old apk").expect("an APK");
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options()
        .write(true)
        .open(&apk)
        .and_then(|f| f.set_modified(hour_ago))
        .expect("age the APK");
    let src = tree.join("app/src/androidTest");
    std::fs::create_dir_all(&src).expect("the sources' directory");
    std::fs::write(src.join("RunnerTest.kt"), "class RunnerTest").expect("a source");
    executable(
        &tree.join("gradlew"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> \"$0.trace\"\nprintf 'a new apk' > '{}'\nexit 0\n",
            apk.display()
        ),
    );
    tree.join("gradlew.trace")
}

#[test]
fn runner_up_on_android_builds_the_apk_and_brings_the_runner_up() {
    let dir = super::scratch::scratch("android-up-built");
    let root: &Path = &dir;
    let gradle_asked = a_checkout_whose_apk_is_older_than_its_sources(root);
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
             *' install '*) echo Success ;;\n\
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
    std::thread::spawn(move || answer_as_a_runner_seeing_an_app(listener, started));

    let port_arg = port.to_string();
    let line = [
        "runner",
        "up",
        "--platform",
        "android",
        "--device",
        EMULATOR,
        "--runner-port",
        &port_arg,
        "--json",
    ];
    let out = smix(&machine, &line)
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
    // the stand-in the command started does not outlive the test
    let instruments: Vec<u32> = std::fs::read_to_string(&pids)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().parse().expect("a pid"))
        .collect();
    for pid in &instruments {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }

    assert_eq!(out.status.code(), Some(0), "{said}");
    let gradle = std::fs::read_to_string(&gradle_asked).unwrap_or_default();
    assert_eq!(
        gradle.lines().collect::<Vec<_>>(),
        [":app:assembleDebugAndroidTest --console=plain"],
        "gradle was not run once for the APK older than its sources:\n{said}"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(APK)).expect("the APK"),
        "a new apk"
    );
    let adb = std::fs::read_to_string(tools.join("adb.trace")).unwrap_or_default();
    let installed: Vec<&str> = adb.lines().filter(|l| l.contains(" install ")).collect();
    assert_eq!(installed.len(), 1, "{adb}");
    assert!(installed[0].ends_with("app-debug-androidTest.apk"), "{adb}");
    assert_eq!(
        instruments.len(),
        1,
        "one bring-up starts one runner:\n{said}"
    );
    let result = super::a_json_answer_is_one_object::object(&out, "smix runner up --json");
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["verb"], "runner up", "{result}");
    assert_eq!(
        result["device"],
        serde_json::json!({ "id": EMULATOR, "kind": "emulator" }),
        "{result}"
    );
    let rows: Vec<(u16, u32)> = store::read(&leases, EMULATOR)
        .expect("the ledger reads")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter_map(|r| {
            if let Resource::AndroidRunner { port, proc, .. } = r {
                Some((*port, proc.pid))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(rows, [(port, instruments[0])], "{said}");
}
