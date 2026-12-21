//! The smix binary as every test here starts it.
//!
//! smix asks the adb server on `ANDROID_ADB_SERVER_PORT`, or 5037, which
//! emulators there are, and then dials each listed emulator's console on
//! the port in its serial. A test that left the variable unset heard the
//! machine's own server, which lists the real emulators, and so reached
//! their consoles with the developer's token. Here the variable names a
//! port nobody listens on, `ANDROID_HOME` names an SDK whose adb fails
//! (see `no_adb_sdk`; a test with an adb of its own sets it again), and
//! the device variables of the shell the tests were started from are
//! dropped so no real serial comes in. `PATH` starts with a stand-in
//! `xcrun` (see `xcrun_stand_in`), so no simulator or phone of the
//! machine is listed either. `SMIX_RUNNER_PORT` names a port nobody
//! listens on: a command given no port of its own would otherwise ask
//! 22087 or 28080 of this machine, where another's runner may answer and
//! turn or tap its device; `the_smix_binary_keeps_its_port` holds every
//! test command to it.

use std::process::Command;
use std::sync::OnceLock;

use super::no_adb_sdk::no_adb_sdk;
use super::nobody_listens::{NobodyListens, nobody_listens};
use super::xcrun_stand_in::host_path;

/// The port every smix started here asks for an adb server, held for the
/// whole test binary.
pub(crate) fn adb_server() -> &'static str {
    static PORT: OnceLock<NobodyListens> = OnceLock::new();
    PORT.get_or_init(nobody_listens)
}

/// The port a command asks for a runner when its test names none.
fn no_runner() -> &'static str {
    static PORT: OnceLock<NobodyListens> = OnceLock::new();
    PORT.get_or_init(nobody_listens)
}

/// `smix` with no adb server, no adb client, no `xcrun` but the stand-in
/// and no device of the surrounding shell; a test that clears the
/// environment sets `adb_server()`, `no_adb_sdk()` and a `PATH` from
/// `xcrun_stand_in` again.
pub(crate) fn smix() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_smix"));
    command
        .env("ANDROID_ADB_SERVER_PORT", adb_server())
        .env("ANDROID_HOME", no_adb_sdk())
        .env("PATH", host_path())
        .env("SMIX_RUNNER_PORT", no_runner())
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_DEVICE")
        .env_remove("ANDROID_SERIAL");
    command
}

/// Every test command starts here, so one that names no port asks this one.
#[test]
fn a_command_that_names_no_port_asks_a_port_nobody_listens_on() {
    let set = smix()
        .get_envs()
        .find(|(k, _)| *k == "SMIX_RUNNER_PORT")
        .and_then(|(_, v)| v?.to_str()?.parse::<u16>().ok())
        .expect("the port is set");
    assert!(![22087, 28080].contains(&set), "{set}");
    let refused = std::net::TcpStream::connect(("127.0.0.1", set)).expect_err("nobody listens");
    assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
}
