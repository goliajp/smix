//! A runner's command on a kind of device it does nothing on is refused with
//! the sentence of the platform table, and nothing is asked of the device.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_failure_says_whose_it_is::registered;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::SIMULATOR;
use smix_sdk::device_control::runner_availability;
use smix_simctl::registry::DeviceKind;

const PHONE: &str = "00008999-000A11C0FFEE002E";

fn a_host(tag: &str) -> Host {
    let host = Host::with_adb(tag, "*) exit 1;;");
    host.xcrun("*) exit 1;;");
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a workspace");
    registered(&host, "sim-a", SIMULATOR, DeviceKind::Simulator, None);
    let avd = Some("made-up-avd");
    registered(&host, "emu-a", "emulator-5998", DeviceKind::Emulator, avd);
    registered(&host, "phone-a", PHONE, DeviceKind::PhysicalIos, None);
    host
}

#[test]
fn each_is_refused_with_its_own_cell_and_asks_nothing() {
    let host = a_host("runner-table");
    let app = ["--app", "a.b"];
    let mut walked = 0;
    for (command, device, kind, more) in [
        ("runner cycle", "emu-a", DeviceKind::Emulator, &[][..]),
        ("runner supervise", "emu-a", DeviceKind::Emulator, &[]),
        ("runner uninstall", "sim-a", DeviceKind::Simulator, &[]),
        ("runner forward", "sim-a", DeviceKind::Simulator, &[]),
        ("capsule up", "emu-a", DeviceKind::Emulator, &app),
        ("capsule down", "phone-a", DeviceKind::PhysicalIos, &[]),
    ] {
        let asked = || (host.asked(), host.asked_xcrun());
        let before = asked();
        let words: Vec<&str> = command.split(' ').collect();
        let line = [&words[..], &["--device", device], more].concat();
        let out = host.run(&line);
        assert_eq!(out.status.code(), Some(1), "{command}: {}", text(&out));
        let cell = runner_availability(&command.replace(' ', "_"), kind).expect("a row");
        let wanted = cell.refusal(device).expect("a refused cell");
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(said.trim_end(), format!("error: {wanted}"), "{command}");
        assert_eq!(asked(), before, "{command} asked a tool");
        if !["runner supervise", "runner forward"].contains(&command) {
            let out = host.run(&[&line[..], &["--json"]].concat());
            assert_eq!(object(&out, command)["cause"], "flow", "{command}");
        }
        walked += 1;
    }
    assert_eq!(walked, 6);
}

/// With a port and no device there is no kind to ask a table about.
#[test]
fn a_cycle_by_port_alone_is_not_refused_by_the_table() {
    let host = a_host("runner-table-by-port");
    let port = super::nobody_listens::nobody_listens();
    let out = host.run(&["runner", "cycle", "--runner-port", &port]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(!text(&out).contains("cannot do this"), "{}", text(&out));
    assert!(text(&out).contains(&*port), "{}", text(&out));
}
