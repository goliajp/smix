//! `smix sim launch … -- <args>` on Android takes its arguments in pairs. A
//! number that does not pair is refused from the command line alone: adb is
//! asked for nothing, not even whether the device is there.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;

#[test]
fn an_odd_number_is_refused_before_adb_is_asked() {
    let host = Host::with_adb("odd-arguments", &listed());
    let launch = ["sim", "launch", "--device", EMULATOR, "--app", APP, "--"];
    let odd = [&launch[..], &["--debug", "mode", "fast"]].concat();
    let out = host.run(&odd);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("3 is an odd number"), "{said}");
    assert!(said.contains("`--debug`, `fast`"), "{said}");
    assert_eq!(host.asked(), Vec::<String>::new());

    let even = [&launch[..], &["mode", "fast"]].concat();
    host.run(&even);
    assert!(!host.asked().is_empty(), "a pair went no further");
}
