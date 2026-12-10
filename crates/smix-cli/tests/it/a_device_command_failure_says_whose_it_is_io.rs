//! What goes into and out of a device: `smix sim screenshot` and `reverse`,
//! one row a place a sentence is built. `sim exec` takes no `--json`, so
//! its two places are held where they are built.

use smix_lease::store::LeaseDir;

use super::a_device_change_is_read_back::{Host, listed};
use super::a_device_command_failure_says_whose_it_is::{Driven, Row, drive};
use super::every_command_answers_in_json::EMULATOR;

fn a_picture_with_nowhere_to_go() -> Driven {
    let host = Host::with_adb(
        "whose-shot-unwritten",
        &format!("{}\n*screencap*) printf 'a picture';;", listed()),
    );
    let out = host.at("no-such-directory/shot.png");
    Driven {
        out: host.run(&["sim", "screenshot", "--device", EMULATOR, &out, "--json"]),
        said: format!("write {out}: No such file or directory (os error 2)"),
    }
}

/// A host whose ledger for the emulator does not read, and what reading
/// it says.
fn with_a_ledger_that_does_not_read(tag: &str) -> (Host, String) {
    let host = Host::with_adb(tag, &listed());
    let leases = host.machine.join("leases");
    std::fs::create_dir_all(&leases).expect("mkdir");
    std::fs::write(leases.join(format!("{EMULATOR}.json")), "not a ledger").expect("write");
    let said = smix_lease::store::read(&LeaseDir::at(&leases), EMULATOR)
        .expect_err("it does not read")
        .to_string();
    (host, said)
}

fn a_route_opened_and_not_written_down() -> Driven {
    let (host, said) = with_a_ledger_that_does_not_read("whose-reverse-unwritten");
    let line = ["sim", "reverse", "--device", EMULATOR, "8081", "--json"];
    Driven {
        out: host.run(&line),
        said,
    }
}

fn a_route_closed_and_not_struck_out() -> Driven {
    let (host, said) = with_a_ledger_that_does_not_read("whose-reverse-unstruck");
    let line = ["sim", "reverse", "--device", EMULATOR, "8081", "--remove"];
    Driven {
        out: host.run(&[&line[..], &["--json"]].concat()),
        said,
    }
}

const IO: [Row; 3] = [
    Row {
        origin: "cmd/sim_io.rs:sim, the screenshot's file",
        cause: "host",
        drive: a_picture_with_nowhere_to_go,
    },
    Row {
        origin: "cmd/sim_io.rs:sim, reverse: the route in the ledger",
        cause: "host",
        drive: a_route_opened_and_not_written_down,
    },
    Row {
        origin: "cmd/sim_io.rs:sim, reverse --remove: the route in the ledger",
        cause: "host",
        drive: a_route_closed_and_not_struck_out,
    },
];

#[test]
fn a_failed_io_command_says_whose_failure_it_is() {
    assert_eq!(drive(&IO), IO.len());
    assert_eq!(IO.len(), 3);
}
