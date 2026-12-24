//! Stand-ins for the tools a bring-up starts, and the process it is
//! watched in. No device is asked anything.
#![allow(dead_code, reason = "each test binary uses the part it needs")]

use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

/// Set in the process that runs the bring-up itself.
pub const CASE: &str = "SMIX_TEST_BRING_UP_CASE";

pub fn executable(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("write a stand-in");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// A stand-in that writes its pid beside itself and then only waits.
pub const WAITS: &str = "echo $$ >> \"$0.pids\"\nexec sleep 300";

/// Writes each call on a line of its own beside itself; to the device
/// listing it answers with the file beside it, to anything else it fails.
/// The machine's own `xcrun simctl` is never reached: on a host where it
/// has not run yet, its listing can take the whole minute smix waits for it.
pub const RECORDS_AND_LISTS: &str = "echo \"$*\" >> \"$0.calls\"\n\
    [ \"$*\" = 'simctl list devices -j' ] || exit 1\n\
    cat \"$0.lists\"";

/// `simulator`, listed under a watch runtime: the only runtime whose
/// scheme differs from a phone's, so the scheme built with says the
/// listing was read.
pub fn listing(simulator: &str) -> String {
    format!(
        r#"{{"devices":{{"com.apple.CoreSimulator.SimRuntime.watchOS-27-2":[{{"udid":"{simulator}","name":"a made-up watch","state":"Shutdown","isAvailable":true}}]}}}}"#
    )
}

/// Every call the stand-in `xcrun` in `root` took, its arguments on one
/// line each.
pub fn xcrun_calls(root: &Path) -> Vec<String> {
    std::fs::read_to_string(root.join("xcrun.calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

pub fn pids_in(file: &Path) -> Vec<u32> {
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

/// Kills, when the test ends however it ends, every process whose pid a
/// stand-in wrote into one of these files, and the children given to it.
pub struct Started {
    pub pid_files: Vec<PathBuf>,
    pub children: Vec<std::process::Child>,
}

impl Drop for Started {
    fn drop(&mut self) {
        for pid in self.pid_files.iter().flat_map(|f| pids_in(f)) {
            let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
        }
        for child in &mut self.children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn running(pid: u32) -> bool {
    smix_lease::holder::identify_checked(pid)
        .expect("the process table answers")
        .is_some()
}

pub fn gone_within(pid: u32, limit: Duration) -> bool {
    let deadline = smix_adb::wait::Deadline::after(limit);
    loop {
        let look = deadline.look();
        if !running(pid) {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Run the test `name` again in `root` as the process that brings a
/// runner up, and give back everything it said.
pub fn bring_up_in(root: &Path, name: &str, case: &str, env: &[(&str, &str)]) -> String {
    // a case with no adb of its own gets one that fails, so a /usr/bin/adb
    // on the PATH below does not start a server that finds the machine's
    // emulators
    let tools = root.join("sdk/platform-tools");
    if !tools.join("adb").exists() {
        std::fs::create_dir_all(&tools).expect("the test's directory is writable");
        executable(&tools.join("adb"), "exit 1");
    }
    let out: Output = Command::new(std::env::current_exe().expect("this test's binary"))
        .args(["--exact", name, "--nocapture"])
        .current_dir(root)
        .env_clear()
        // nothing listens on port 1: the machine's adb server, which lists
        // its real emulators, is not asked
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("HOME", root)
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.display(),
                root.join("sdk/platform-tools").display()
            ),
        )
        .env("ANDROID_HOME", root.join("sdk"))
        .env("SMIX_MACHINE_DIR", root)
        .env(CASE, case)
        .envs(env.iter().copied())
        .output()
        .expect("run the bring-up");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "the bring-up process failed:\n{said}");
    said
}

pub fn forwards(leases: &LeaseDir, device: &str) -> Vec<(u16, ProcIdentity)> {
    smix_lease::store::read(leases, device)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter_map(|r| {
            if let Resource::PortForward {
                local_port, proc, ..
            } = r
            {
                Some((*local_port, proc.clone()))
            } else {
                None
            }
        })
        .collect()
}

/// A port that takes connections from the moment `marker` exists, and
/// says nothing on them: it stands where the forwarder's listener would
/// be once the stand-in forwarder has started, as a pipe to a device with
/// no runner does.
pub fn a_port_answering_once(marker: PathBuf) -> u16 {
    let port = a_port_answering_now(false);
    std::thread::spawn(move || {
        while !marker.exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        hold(TcpListener::bind(("127.0.0.1", port)).expect("bind the port again"));
    });
    port
}

/// A closed port; with `held`, one a listener of this process already
/// takes connections on.
pub fn a_port_answering_now(held: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    if held {
        std::thread::spawn(move || hold(listener));
    } else {
        keep_its_port(&listener);
    }
    port
}

/// Have the system give `listener`'s port to no other listener until this
/// process ends, also once `listener` is gone: the port then refuses
/// connections, and can be bound again. One only given back can be the next
/// test's a moment later, whose stand-in runner then answers on it.
/// Called before anybody is told the port.
pub fn keep_its_port(listener: &TcpListener) {
    let near = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
    let (far, _) = listener.accept().expect("the connection");
    Box::leak(Box::new((near, far)));
}

fn hold(listener: TcpListener) {
    for stream in listener.incoming() {
        drop(stream);
    }
}

/// Answer every connection on `listener` as a runner's server would: a
/// 503 until `serving` says so, then a 200 on `/health`, `windows` on
/// `/windows` and a 404 on anything else.
pub fn answer_as_a_runner(listener: &TcpListener, windows: &str, serving: impl Fn() -> bool) {
    use std::io::{Read, Write};
    for conn in listener.incoming() {
        let Ok(mut sock) = conn else { return };
        let mut scratch = [0u8; 2048];
        let n = sock.read(&mut scratch).unwrap_or(0);
        let asked = String::from_utf8_lossy(&scratch[..n]);
        let line = asked.lines().next().unwrap_or("");
        let (status, body) = if !serving() {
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

/// A process that has ended, for a row to name.
pub fn ended() -> ProcIdentity {
    let mut child = std::process::Command::new("true").spawn().expect("true");
    let pid = child.id();
    child.wait().expect("reap");
    ProcIdentity {
        pid,
        started_at: "Thu Jan  1 00:00:00 1970".into(),
        cmd: "xcodebuild test".into(),
    }
}

/// How many rows of `device` in the ledger under `root` are `is`.
pub fn rows(root: &Path, device: &str, is: impl Fn(&Resource) -> bool) -> usize {
    smix_lease::store::read(&LeaseDir::at(root.join("leases")), device)
        .expect("read the ledger")
        .iter()
        .flat_map(|l| l.known_resources())
        .filter(|r| is(r))
        .count()
}

/// The stand-in `xcrun` in `root` was never started.
pub fn xcrun_never_asked(root: &Path, said: &str) {
    let calls = xcrun_calls(root);
    assert!(calls.is_empty(), "xcrun was asked {calls:?}:\n{said}");
}
