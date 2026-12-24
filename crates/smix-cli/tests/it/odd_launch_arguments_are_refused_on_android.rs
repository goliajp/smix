//! `smix sim launch … -- <args>` on Android takes its arguments in pairs. A
//! number that does not pair is refused from the command line alone: adb is
//! asked for nothing, not even whether the device is there.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;

#[test]
fn an_odd_number_is_refused_before_adb_is_asked() {
    let host = Host::with_adb("odd-arguments", &listed());
    // which serial an AVD has is adb's to say
    let avd = "made-up-avd";
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).expect("the temp dir is writable");
    std::fs::write(avds.join(format!("{avd}.ini")), "").expect("the temp dir is writable");
    let register = ["sim", "register", "emu", "--device", EMULATOR];
    let out = host.run(&[&register[..], &["--kind", "emulator", "--avd", avd]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let before = host.asked();
    let launch = ["sim", "launch", "--device", "emu", "--app", APP, "--"];
    let odd = [&launch[..], &["--debug", "mode", "fast"]].concat();
    let out = host.run(&odd);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(0), "{said}");
    assert!(said.contains("3 is an odd number"), "{said}");
    assert!(said.contains("`--debug`, `fast`"), "{said}");
    assert_eq!(host.asked(), before);

    let even = [&launch[..], &["mode", "fast"]].concat();
    host.run(&even);
    assert_ne!(host.asked(), before, "a pair went no further");
}
