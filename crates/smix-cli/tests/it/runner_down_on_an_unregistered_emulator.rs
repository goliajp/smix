//! `smix runner down --device <serial>` on an emulator the registry does not
//! know stops that emulator's runner, with no `--platform`, and nothing of
//! another device's.

use super::a_scope_is_taken_in_turn::{smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable};
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;

const OTHER: &str = "emulator-5996";

#[test]
fn the_runner_of_the_named_emulator_alone_is_stopped() {
    let (m, port) = a_workspace("down-unregistered");
    let tools = m.join("sdk/platform-tools");
    std::fs::create_dir_all(&tools).expect("the temp dir is writable");
    let asked = m.join("asked");
    let host_port = port.port();
    executable(
        &tools.join("adb"),
        &format!(
            "#!/bin/sh\n\
             echo \"$*\" >> {asked}\n\
             case \"$*\" in\n\
             devices*) echo 'List of devices attached'\n\
             printf '{EMULATOR}\\tdevice\\n{OTHER}\\tdevice\\n';;\n\
             *forward*--list*) printf '{EMULATOR} tcp:{host_port} tcp:28080\\n\
             {OTHER} tcp:28999 tcp:28080\\n';;\n\
             *pidof*) exit 1;;\n\
             esac\n",
            asked = asked.display()
        ),
    );
    let leases = LeaseDir::at(m.join("leases"));
    for (serial, port) in [(EMULATOR, host_port), (OTHER, 28999)] {
        let row = Resource::AndroidRunner {
            port,
            serial: serial.into(),
            proc: a_process_that_has_ended(),
            bundle: None,
        };
        smix_lease::store::add_resource(&leases, serial, row).expect("record a runner");
    }
    let out = smix(&m, &["runner", "down", "--device", EMULATOR])
        .env(
            "PATH",
            format!("{}:{}", tools.display(), super::xcrun_stand_in::host_path()),
        )
        .env("ANDROID_HOME", m.join("sdk"))
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", &m)
        .current_dir(&m)
        .output()
        .expect("smix runs");
    assert!(out.status.success(), "{}", text(&out));

    let asked = std::fs::read_to_string(&asked).expect("adb was asked");
    let stopped = format!("-s {EMULATOR} shell am force-stop dev.smix.runner.test");
    assert!(asked.contains(&stopped), "{asked}");
    assert!(
        asked.contains(&format!("--remove tcp:{host_port}")),
        "{asked}"
    );
    // a listing of the running emulators asks each its name, and no more
    let others: Vec<&str> = asked.lines().filter(|l| l.contains(OTHER)).collect();
    let reads = others.iter().all(|l| l.ends_with(" emu avd name"));
    assert!(reads && !asked.contains("28999"), "{asked}");
    let rows = |serial| {
        smix_lease::store::read(&leases, serial)
            .expect("the ledger reads")
            .map_or(0, |lease| lease.known_resources().count())
    };
    assert_eq!((rows(EMULATOR), rows(OTHER)), (0, 1));
    std::fs::remove_dir_all(&m).unwrap();
}
