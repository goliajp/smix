//! Settling what a device's last holder left when its old port is another
//! device's by now, and the commands a refused port gives.

use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::host_state_is_read_back::a_workspace;
use super::runner_down_two_live_rows::{B, StandIn, leases, rows_of, runner_on};
use std::process::Command;

/// A command that takes a device settles what its last holder left, and the
/// port in that ledger is another device's by now.
// red when the lease's settling looks the runner up by its port
#[test]
fn a_command_that_takes_a_device_leaves_the_other_runner_on_its_old_port() {
    let host = super::a_device_change_is_read_back::Host::new("two-rows-settled");
    host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
    let (_, port) = a_workspace("two-rows-settled-port");
    let m = &host.machine;
    let gone = super::host_state_is_read_back::a_process_that_has_ended;
    let b = StandIn::called("xcodebuild-b", m);
    runner_on(m, SIMULATOR, port.port(), &gone());
    runner_on(m, B, port.port(), &b.proc);
    smix_lease::store::set_holder(&leases(m), SIMULATOR, gone()).expect("the holder is gone");

    let out = host.run(&["sim", "keychain-reset", "--device", SIMULATOR]);
    let said = text(&out);
    assert!(b.runs(), "{said}");
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!((rows_of(m, SIMULATOR), rows_of(m, B)), (0, 1), "{said}");
    assert!(
        said.contains(&format!(
            "settled first: runner on port {port}: launcher already exited; its row was dropped, \
             and the port was not asked: {B}'s runner is also recorded on it"
        )),
        "{said}"
    );
}

/// What a refusal prints to look by hand runs as it is printed, with the
/// ledger that did not read named and with none to name.
// red when the words for the device are put after `--device`
#[test]
fn the_commands_a_refused_port_gives_run_as_printed() {
    let mut ran = Vec::new();
    for named in [true, false] {
        let host = super::a_device_change_is_read_back::Host::new("port-advice");
        host.xcrun(&super::a_simulator_change_is_read_back::simulator(&host));
        std::fs::create_dir_all(host.dir.path().join(".smix")).expect("the temp dir is writable");
        let (_, port) = a_workspace("port-advice-port");
        let m = &host.machine;
        if named {
            std::fs::create_dir_all(m.join("leases")).expect("the ledgers");
            let broken = m.join("leases").join(format!("{SIMULATOR}.json"));
            std::fs::write(broken, "{not json").expect("break it");
        } else {
            std::fs::write(m.join("leases"), "no directory").expect("ledgers that do not list");
        }
        let out = host.run(&["runner", "down", "--runner-port", &port.to_string()]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(said.contains("who holds the device behind port"), "{said}");
        let (_, advice) = said.split_once("Check by hand: ").expect("the advice");
        for command in advice.split('`').skip(1).step_by(2) {
            let words: Vec<&str> = command.split(' ').collect();
            let out = match words.as_slice() {
                ["smix", args @ ..] => host.run(args),
                _ => Command::new("/bin/sh")
                    .args(["-c", command])
                    .output()
                    .expect("sh runs"),
            };
            // `smix status` ran and says the same ledger does not read
            let looked = match words[0] {
                "smix" => out.status.code() == Some(1) && text(&out).contains("could not be"),
                _ => out.status.success(),
            };
            assert!(looked, "{command}: {}", text(&out));
            ran.push(words[..words.len().min(3)].join(" "));
        }
    }
    assert_eq!(ran.len(), 3, "{ran:?}");
    assert_eq!(ran[0], "smix status --device");
    assert!(ran[1].starts_with("cat "), "{ran:?}");
    assert_eq!(ran[2], "smix status");
}
