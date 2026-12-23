//! `sim settings hardware-keyboard=on` beside a recorded runner whose port
//! refuses the connection: what the device reports is not read, and a read
//! that was not made is said, not looked for again. Debug builds only, as
//! the stand-in for CoreSimulator is.
#![cfg(debug_assertions)]

use super::a_device_change_is_read_back::read_back;
use super::a_keyboard_set_on_is_read_until_the_device_reports_it::switched;
use super::nobody_listens::nobody_listens;
use std::time::Duration;

/// The read after the change fails at once and ends the looking: the
/// sentence names the port and carries no time looked for.
#[test]
fn a_keyboard_beside_a_runner_that_refuses_the_connection_is_not_looked_for() {
    let port = nobody_listens();
    let (said, took) = switched("keyboard-refused", "on", port.port(), false);
    read_back(&said, Err("hardware-keyboard was set to on"));
    assert_eq!(
        said["why"],
        format!(
            "hardware-keyboard was set to on and was not read back: the runner recorded on port \
             {port} could not be reached, so whether a hardware keyboard is connected was not read"
        ),
        "{said}"
    );
    assert!(
        took < Duration::from_secs(3),
        "it returned after {took:?}: {said}"
    );
}
