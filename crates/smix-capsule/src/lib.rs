//! Runner lifecycle: bring an XCUITest runner up on a simulator, ask it
//! whether it is alive, take it down.
//!
//! This lived inside the `smix-cli` binary, which meant no other crate
//! could reach it. The MCP server needs exactly this — an agent that has
//! to ask a human to run `capsule up` in another terminal first is not
//! driving anything — and its only way in would have been to shell out to
//! the CLI. That puts the capability on the consumer's side of the
//! boundary, and leaves two programs agreeing about argv rather than
//! about types.
#![deny(missing_docs)]
// `deny` rather than `forbid`: the tests mutate process environment, which
// edition 2024 makes unsafe, and forbid cannot be lifted where that is the
// point of the test. No non-test code here uses unsafe.
#![deny(unsafe_code)]

// every `println!` in this crate is this, not std's: defined above the
// modules so textual scoping hands it to all of them. See `progress`.
macro_rules! println {
    ($($arg:tt)*) => { $crate::progress::say(format_args!($($arg)*)) };
}

pub mod android_app_window;
mod android_bring_back;
pub mod android_foreground;
mod android_no_app_screen;
mod android_screen_state;
pub mod app_unsettled;
pub mod bring_up;
pub mod budget;
pub mod capsule_runner;
mod device_build_log;
pub mod device_fence;
pub mod emulator_process;
pub mod holder_gate;
pub mod launch_crash;
pub mod left;
pub mod progress;
pub mod reconcile;
mod reconcile_android;
mod reconcile_failure;
pub mod runner;
pub mod runner_android;
mod runner_log;
pub mod runner_rows;
pub mod runner_scheme;
pub mod runner_state;
mod runner_stop;
pub mod runner_view;
pub mod shutdown_gate;
pub mod signing;
mod sim_after_up;
pub mod simulator_boot;
#[cfg(test)]
#[path = "../tests/standins/mod.rs"]
mod standins;
mod test_apk;
mod xctest_log;

pub use runner::{HealthRead, health_ok, read_health, xcodebuild_argv};
