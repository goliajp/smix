//! What `runner up` makes of the list adb gave before anything is installed.

use super::super::device_present;
use smix_adb::AdbError;

const SERIAL: &str = "emulator-5998";

fn row(serial: &str, state: &str) -> (String, String, String) {
    (serial.into(), state.into(), String::new())
}

// red when the list that ran out of time is read as one without the device
#[test]
fn a_list_that_ran_out_of_time_is_not_a_device_that_is_not_there() {
    let refused = device_present(
        SERIAL,
        Err(AdbError::TimedOut {
            subcommand: "devices -l".into(),
            serial: None,
            after: smix_adb::bounded::SERVER_BOUND,
        }),
    );
    assert_eq!(
        refused.map_err(|e| e.to_string()),
        Err(
            "whether emulator-5998 is ready could not be read: adb devices -l did not answer in \
             30 s. Nothing was installed or started on it. Run the command again once `adb \
             devices` answers."
                .into()
        )
    );
}

#[test]
fn a_device_is_ready_when_adb_lists_it_as_device() {
    let said = |listed| device_present(SERIAL, listed).expect("adb said");
    assert!(said(Ok(vec![row("R0", "device"), row(SERIAL, "device")])));
    assert!(!said(Ok(vec![row("R0", "device"), row(SERIAL, "offline")])));
    // an adb that cannot be run lists nothing
    assert!(!said(Err(AdbError::BinaryNotFound)));
}
