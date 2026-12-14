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
//! machine is listed either.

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
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_DEVICE")
        .env_remove("ANDROID_SERIAL");
    command
}
