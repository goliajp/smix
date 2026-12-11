//! The rows that need a runner this machine records as running, or a
//! phone's ledger: what `runner up` compares before it builds, and what a
//! command refuses beside a runner.

use std::process::Output;

use super::a_device_change_is_read_back::Host;
use super::a_runner_failure_says_whose_it_is::{
    PHONE, Row, SIMULATOR, driven, host, leases, registered, run, with_a_simulator,
};
use smix_lease::Resource;
use smix_simctl::registry::DeviceKind;

/// A runner row that names this test's own process: one that is running.
fn a_running_runner_recorded(host: &Host, id: &str, port: u16) {
    let proc = smix_lease::holder::identify_checked(std::process::id())
        .expect("the process table reads")
        .expect("this process is in it");
    let runner = Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    };
    smix_lease::store::add_resource(&leases(host), id, runner).expect("record the runner");
}

fn with_a_phone(tag: &str) -> Host {
    let host = host(tag);
    registered(&host, "phone", PHONE, DeviceKind::PhysicalIos, None);
    host
}

fn up_on_the_phone(host: &Host) -> Output {
    let line = [
        "runner",
        "up",
        "--device",
        "phone",
        "--app",
        "com.example.app",
    ];
    run(
        host,
        &[&line[..], &["--team", "ABCDE12345", "--json"]].concat(),
    )
}

fn up_on_a_phone_whose_ledger_does_not_read() -> Output {
    let host = with_a_phone("up-ledger-unread");
    let ledger = leases(&host).path().join(format!("{PHONE}.json"));
    std::fs::create_dir_all(ledger.parent().expect("a directory")).expect("the ledgers' place");
    std::fs::write(ledger, "{ not a ledger").expect("write");
    up_on_the_phone(&host)
}

fn up_naming_a_team_for_a_runner_with_no_record() -> Output {
    let host = with_a_phone("up-no-record");
    a_running_runner_recorded(&host, PHONE, 22988);
    up_on_the_phone(&host)
}

/// `runner up` with no team, where a `security` first on `PATH` lists
/// one signing identity for each of `teams` and an `openssl` beside it
/// reads the team out of the certificate `security` hands over.
fn up_with_no_team_where_the_keychain_holds(tag: &str, teams: &[&str]) -> Output {
    use std::os::unix::fs::PermissionsExt;
    let host = with_a_phone(tag);
    let listed: Vec<String> = teams
        .iter()
        .map(|team| format!("echo '  1) 0A \"Apple Development: A PERSON ({team})\"'"))
        .collect();
    let security = format!(
        "#!/bin/sh\ncase \"$1\" in\nfind-certificate) echo \"$3\";;\n*) :\n{}\n;;\nesac\n",
        listed.join("\n")
    );
    let openssl =
        "#!/bin/sh\nread name\nteam=${name##*(}\necho \"subject=CN=a, OU=${team%)*}, O=b\"\n";
    for (name, script) in [("security", security.as_str()), ("openssl", openssl)] {
        let tool = host.dir.path().join("bin").join(name);
        std::fs::write(&tool, script).expect("write");
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let line = [
        "runner",
        "up",
        "--device",
        "phone",
        "--app",
        "com.example.app",
    ];
    run(&host, &[&line[..], &["--json"]].concat())
}

fn up_with_no_team_and_no_identity() -> Output {
    up_with_no_team_where_the_keychain_holds("up-no-identity", &[])
}

fn up_with_no_team_and_two_identities() -> Output {
    up_with_no_team_where_the_keychain_holds("up-two-teams", &["ZZTEAM0001", "ZZTEAM0002"])
}

fn a_reboot_beside_a_runner() -> Output {
    let host = with_a_simulator("beside-a-runner");
    a_running_runner_recorded(&host, SIMULATOR, 22989);
    let line = [
        "sim",
        "keyboard",
        "--device",
        "sim-a",
        "--full-access",
        "on",
    ];
    run(&host, &[&line[..], &["--reboot", "--json"]].concat())
}

const ROWS: [Row; 5] = [
    Row {
        origin: "smix-capsule signing.rs:resolve_team (NoIdentity)",
        fails: "no team is named and this machine's keychain holds no signing identity",
        cause: "host",
        says: "no Apple Development signing identity on this machine",
        drive: up_with_no_team_and_no_identity,
    },
    Row {
        origin: "smix-capsule signing.rs:resolve_team (Ambiguous)",
        fails: "the caller names no team where the keychain holds two",
        cause: "flow",
        says: "this machine has development identities for 2 teams: ZZTEAM0001, ZZTEAM0002",
        drive: up_with_no_team_and_two_identities,
    },
    Row {
        origin: "cmd/runner/built_as.rs:of_the_runner_there (read the ledger)",
        fails: "the phone's ledger on this machine does not read",
        cause: "host",
        says: "00000000-0000000000000C1A",
        drive: up_on_a_phone_whose_ledger_does_not_read,
    },
    Row {
        origin: "cmd/runner/built_as.rs:serving (no record)",
        fails: "the caller names a team for a runner whose signing nothing recorded",
        // the machine holds no record of that build; the caller's team is valid
        cause: "host",
        says: "so --team ABCDE12345 cannot be compared",
        drive: up_naming_a_team_for_a_runner_with_no_record,
    },
    Row {
        origin: "runner_target.rs:refuse_beside_a_runner",
        fails: "a runner this machine records as running holds the simulator",
        cause: "host",
        says: "has a runner up on port 22989, and a reboot would kill it",
        drive: a_reboot_beside_a_runner,
    },
];

#[test]
fn a_failed_runner_up_or_a_command_refused_beside_a_runner_says_whose_failure_it_is() {
    assert_eq!(driven(&ROWS), ROWS.len());
    assert_eq!(ROWS.len(), 5);
}
