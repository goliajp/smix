//! A command that returns a non-zero exit code of its own, without an
//! error value, prints its own failure under `--json`: whose failure it
//! is and the sentence it said. The object a command that printed nothing
//! is given at its end says only that nobody was named; no row of the
//! table below may reach it.

use std::io::Write;
use std::process::{Output, Stdio};

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;

/// The sentence of the object a command that printed nothing is given.
const UNSAID: &str = "the command ended with a non-zero exit code and printed no result; \
                      what it said is on stderr";

const A_FLOW: &str = "appId: com.example\n---\n- tapOn: OK\n";

/// One place that returns its exit code itself, driven.
struct Row {
    place: &'static str,
    drive: fn(&Host) -> Output,
    exit: i32,
    cause: &'static str,
}

fn piped(host: &Host, args: &[&str], stdin: &[u8]) -> Output {
    let mut child = host
        .command(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("smix runs");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(stdin)
        .expect("stdin takes the bytes");
    child.wait_with_output().expect("smix ends")
}

/// The machine's ledger directory is a file: no ledger can be listed.
fn ledgers_unlisted(host: &Host) {
    std::fs::create_dir_all(&*host.machine).expect("the machine dir");
    std::fs::write(host.machine.join("leases"), b"not a directory").expect("write");
}

fn a_flow(host: &Host, name: &str, yaml: &str) -> String {
    let path = host.at(name);
    std::fs::write(&path, yaml).expect("write a flow");
    path
}

const ROWS: &[Row] = &[
    Row {
        place: "migrate_cmd.rs: --in-place with no path",
        drive: |h| h.run(&["migrate", "--in-place", "--json"]),
        exit: 2,
        cause: "flow",
    },
    Row {
        place: "migrate_cmd.rs: stdin that is not text",
        drive: |h| piped(h, &["migrate", "--json"], &[0xff, 0xfe, 0x00]),
        exit: 1,
        cause: "host",
    },
    Row {
        place: "migrate_cmd.rs: stdin that is not a flow",
        drive: |h| {
            piped(
                h,
                &["migrate", "--json"],
                b"appId: [com.t\n---\n- tapOn: {\n",
            )
        },
        exit: 1,
        cause: "flow",
    },
    Row {
        place: "cmd/run.rs: --check over a flow that does not parse",
        drive: |h| {
            let bad = a_flow(h, "bad.yaml", "appId: [com.t\n---\n- tapOn: {\n");
            h.run(&["run", &bad, "--check", "--json"])
        },
        exit: 4,
        cause: "flow",
    },
    Row {
        place: "cmd/run.rs: --check over a flow that is not there",
        drive: |h| {
            let missing = h.at("missing.yaml");
            h.run(&["run", &missing, "--check", "--json"])
        },
        exit: 1,
        cause: "flow",
    },
    Row {
        place: "cmd/sim_io.rs: screenshot to stdout with --json",
        drive: |h| h.run(&["sim", "screenshot", "-", "--device", "made-up", "--json"]),
        exit: 2,
        cause: "flow",
    },
    Row {
        place: "cleanup_cmd.rs: no owner named",
        drive: |h| {
            h.command(&["cleanup", "--json"])
                .env_remove("SMIX_OWNER")
                .output()
                .expect("smix runs")
        },
        exit: 2,
        cause: "flow",
    },
    Row {
        place: "cleanup_cmd.rs: the owner's ledgers cannot be listed",
        drive: |h| {
            ledgers_unlisted(h);
            h.run(&["cleanup", "--owner", "made-up-task", "--json"])
        },
        exit: 1,
        cause: "host",
    },
    Row {
        place: "status_cmd.rs: the ledgers cannot be listed",
        drive: |h| {
            ledgers_unlisted(h);
            h.run(&["status", "--json"])
        },
        exit: 1,
        cause: "host",
    },
    Row {
        place: "cmd/machine.rs: cleanup --orphans whose list does not read",
        drive: |h| {
            ledgers_unlisted(h);
            h.run(&["cleanup", "--orphans", "--json"])
        },
        exit: 1,
        cause: "host",
    },
    Row {
        place: "cmd/run.rs: --parallel --junit, asked with --json",
        drive: |h| {
            let a = a_flow(h, "a.yaml", A_FLOW);
            let b = a_flow(h, "b.yaml", A_FLOW);
            let line = ["run", &a, &b, "--junit", "--json", "--parallel", "2"];
            let devices = ["--device", "FAKE-UDID-1", "--also-device", "FAKE-UDID-2"];
            h.run(&[&line[..], &devices[..]].concat())
        },
        exit: 2,
        cause: "flow",
    },
];

#[test]
fn each_place_that_returns_its_own_exit_code_prints_its_own_failure() {
    let mut driven = 0;
    let mut wrong = Vec::new();
    for row in ROWS {
        let host = Host::new("printed-nothing");
        let out = (row.drive)(&host);
        let what = row.place;
        assert_eq!(out.status.code(), Some(row.exit), "{what}: {}", text(&out));
        let said = object(&out, what);
        assert_eq!(said["ok"], false, "{what}: {said}");
        // a read that failed says each sentence beside what it could not read
        let message = said["message"]
            .as_str()
            .or(said["why"].as_str())
            .or(said["unreadable"][0]["message"].as_str());
        assert!(message.is_some_and(|m| !m.is_empty()), "{what}: {said}");
        if said["cause"] != row.cause || message == Some(UNSAID) {
            wrong.push(format!("{what}: {said}"));
        }
        driven += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 11);
}

/// The places of the list that this file does not drive, each with why;
/// none of them takes the fallback object.
const NOT_DRIVEN_HERE: [(&str, &str); 4] = [
    (
        "cmd/capsule.rs: --runner-port that is not the recorded one, and a runner left answering",
        "both print through `say` and a result's `failed`; they need a capsule record and are \
         driven in a_runner_or_a_capsule_changed_is_read_back.rs",
    ),
    (
        "cmd/runner/up.rs: an Android runner that did not come up",
        "prints `runner_up_failed`; driven in a_failed_android_runner_up_names_what_it_left.rs",
    ),
    (
        "cmd/lease.rs: a lease command's own exit code",
        "each non-zero code of the lease family prints a `Failure` or `say`s before it returns; \
         driven in a_failed_command_prints_whose_failure_it_is.rs",
    ),
    (
        "cmd/run/batch.rs: the worst exit code of a batch",
        "each flow prints its own object, a flow that was not run included; a flow that runs \
         needs a device",
    ),
];

/// A port that still answers `/health` after `runner down` named it: the
/// stop did not empty it. The listener is the test's own, on a port of its
/// own, and no ledger names a device.
#[test]
fn a_runner_that_did_not_stop_says_whose_failure_it_is() {
    use std::io::Read;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
            );
        }
    });
    let (m, _) = super::host_state_is_read_back::a_workspace("down-not-stopped");
    let port_text = port.to_string();
    let out = super::a_scope_is_taken_in_turn::smix(
        &m,
        &["runner", "down", "--runner-port", &port_text, "--json"],
    )
    .env("HOME", &*m)
    .env_remove("SMIX_RUNNER_PORT")
    .current_dir(&*m)
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix runner down --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["after"]["answers"], true, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
}

#[test]
fn each_place_not_driven_here_says_why() {
    assert_eq!(NOT_DRIVEN_HERE.len(), 4);
    for (place, why) in NOT_DRIVEN_HERE {
        assert!(why.len() > 40, "{place}: {why}");
    }
}

/// A flow `--in-place` cannot write back: the failure is the machine's,
/// with the file named and the sentence that stopped it.
fn not_written_back(out: &Output, what: &str, starts: &str) {
    assert_eq!(out.status.code(), Some(1), "{what}: {}", text(out));
    let said = object(out, what);
    assert_eq!(said["ok"], false, "{what}: {said}");
    assert_eq!(said["cause"], "host", "{what}: {said}");
    assert_eq!(said["failed"][0]["cause"], "host", "{what}: {said}");
    let message = said["failed"][0]["message"].as_str().expect("a sentence");
    assert!(message.starts_with(starts), "{what}: {said}");
}

#[cfg(unix)]
#[test]
fn migrate_in_place_that_cannot_write_its_temporary_file_is_the_machine_s() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new("migrate-tmp");
    let dir = host.at("flows");
    std::fs::create_dir(&dir).expect("a flow dir");
    let flow = format!("{dir}/f.yaml");
    std::fs::write(&flow, A_FLOW).expect("write a flow");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    let out = host.run(&["migrate", "--in-place", &flow, "--json"]);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    not_written_back(&out, "a read-only directory", "write tmp ");
}

/// The file itself refuses to be replaced while its directory takes the
/// temporary file: the rename is what fails.
#[cfg(target_os = "macos")]
#[test]
fn migrate_in_place_that_cannot_rename_over_the_flow_is_the_machine_s() {
    let host = Host::new("migrate-rename");
    let flow = a_flow(&host, "f.yaml", A_FLOW);
    let flags = |flag: &str| {
        let done = std::process::Command::new("chflags")
            .args([flag, flow.as_str()])
            .status()
            .expect("chflags runs");
        assert!(done.success(), "chflags {flag}");
    };
    flags("uchg");
    let out = host.run(&["migrate", "--in-place", &flow, "--json"]);
    flags("nouchg");
    not_written_back(&out, "an immutable flow", "rename ");
}

/// An emulator whose kernel changed under the boot: the device did not
/// stay booted, which is the device's own state.
#[test]
fn a_boot_the_device_did_not_keep_names_the_device() {
    use super::a_boot_is_said_last::boots_then;
    use super::a_device_change_is_read_back::listed;
    use super::every_command_answers_in_json::EMULATOR;
    let host = Host::new("boot-cause");
    host.adb(&format!(
        "{}\n{}",
        listed(),
        boots_then(&host.at("gone"), "echo 1; echo id-b; exit 0")
    ));
    let out = host.run(&["sim", "boot", "--device", EMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let said = object(&out, "smix sim boot --json");
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["cause"], "device", "{said}");
}
