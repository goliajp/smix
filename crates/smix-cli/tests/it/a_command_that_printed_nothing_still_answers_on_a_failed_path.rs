//! The failure paths of commands that build their own result: each says
//! whose failure it is as a concrete cause, not only that there is one.

use std::io::Write;
use std::process::Output;

use super::a_command_that_printed_nothing_still_answers::A_FLOW;
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;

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

// a directory where the temporary file goes, so the write fails for any
// user: a mode bit does not stop root, and the gate's machine may run as it
#[test]
fn migrate_in_place_that_cannot_write_its_temporary_file_is_the_machine_s() {
    let host = Host::new("migrate-tmp");
    let dir = host.at("flows");
    std::fs::create_dir(&dir).expect("a flow dir");
    let flow = format!("{dir}/f.yaml");
    std::fs::write(&flow, A_FLOW).expect("write a flow");
    std::fs::create_dir(format!("{dir}/f.smix-migrate.tmp")).expect("a directory in the way");
    let out = host.run(&["migrate", "--in-place", &flow, "--json"]);
    not_written_back(
        &out,
        "a directory in the way of the temporary file",
        "write tmp ",
    );
}

/// The file itself refuses to be replaced while its directory takes the
/// temporary file: the rename is what fails.
#[cfg(target_os = "macos")]
#[test]
fn migrate_in_place_that_cannot_rename_over_the_flow_is_the_machine_s() {
    let host = Host::new("migrate-rename");
    let flow = super::a_command_that_printed_nothing_still_answers::a_flow(&host, "f.yaml", A_FLOW);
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
