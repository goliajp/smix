//! `smix runner up` for a phone whose runner is already there compares
//! the team and the prefix it was given with the ones that runner was
//! built with, before it builds, forwards or cycles anything.
//!
//! It used to keep the runner, print one line saying the value was not
//! applied, and exit 0. The ledger here is written into a machine
//! directory of the test's own, around a process the test started; no
//! command carries `--app`, so one that is not refused stops at the next
//! check, before any device is asked anything.

use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use smix_capsule::runner::build_record::{self, Signed};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};

const PHONE: &str = "00008999-000A11C0FFEE009E";
const ADB: &str = "devices*) echo 'List of devices attached'; exit 0;;";
const BUILT_BY: &str = "ZZTEAM0001";
const PORT: u16 = 22961;
const DOWN_FIRST: &str = "`smix runner down --device phone` first";
/// What a command that was not refused stops at.
const NEXT_CHECK: &str = "no --app passed";

/// A process of the test's own that runs until the test ends it.
struct Running(std::process::Child);

impl Running {
    fn start() -> Self {
        let child = std::process::Command::new("sleep")
            .arg("120")
            .spawn()
            .expect("spawn sleep");
        Self(child)
    }

    fn identity(&self) -> ProcIdentity {
        smix_lease::holder::identify_checked(self.0.id())
            .expect("the process table reads")
            .expect("the process the test started runs")
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill().expect("end the process the test started");
        self.0.wait().expect("reap it");
    }
}

/// A registered phone with a runner recorded around `proc`, built as
/// `signed` says; `None` is a runner whose build left no record.
fn a_phone_with_a_runner(
    tag: &str,
    registered_prefix: Option<&str>,
    proc: ProcIdentity,
    signed: Option<&Signed>,
) -> (Host, LeaseDir) {
    let host = Host::with_adb(tag, ADB);
    let mut line = vec!["sim", "register", "phone", "--device", PHONE];
    line.extend(["--kind", "physical-ios"]);
    if let Some(prefix) = registered_prefix {
        line.extend(["--runner-bundle-prefix", prefix]);
    }
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));

    let leases = LeaseDir::at(host.machine.join("leases"));
    smix_lease::store::add_resource(
        &leases,
        PHONE,
        Resource::Runner {
            port: PORT,
            proc,
            bundle: Some("dev.fixture".into()),
            log: None,
        },
    )
    .expect("record a runner");
    if signed.is_some() {
        build_record::write(&leases, PHONE, signed).expect("record its build");
    }
    (host, leases)
}

fn built(prefix: Option<&str>) -> Signed {
    Signed {
        team: BUILT_BY.into(),
        bundle_prefix: prefix.map(str::to_string),
    }
}

fn up(host: &Host, more: &[&str]) -> std::process::Output {
    let port = PORT.to_string();
    let line = ["runner", "up", "--device", "phone", "--runner-port", &port];
    host.run(&[&line[..], more].concat())
}

fn refused(out: &std::process::Output, parts: &[&str]) {
    let said = text(out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    for part in parts {
        assert!(said.contains(part), "{part:?} is missing:\n{said}");
    }
    assert!(
        !said.contains(NEXT_CHECK),
        "the command went on past a value it could not apply:\n{said}"
    );
}

fn the_runner_row_is_there(leases: &LeaseDir) {
    let lease = smix_lease::store::read(leases, PHONE)
        .expect("read the ledger")
        .expect("the phone has a ledger");
    let runners = lease
        .known_resources()
        .filter(|r| matches!(r, Resource::Runner { .. }))
        .count();
    assert_eq!(runners, 1, "a refusal changed the runner's row");
}

#[test]
fn a_team_or_a_prefix_the_runner_there_was_not_built_with_is_refused() {
    let runner = Running::start();
    let was = built(Some("com.example.a"));
    let (host, leases) = a_phone_with_a_runner("up-differs", None, runner.identity(), Some(&was));

    let out = up(&host, &["--runner-bundle-prefix", "com.example.b"]);
    refused(
        &out,
        &[
            "the runner on phone is already there",
            "--runner-bundle-prefix com.example.b was given and com.example.a is in effect",
            DOWN_FIRST,
        ],
    );

    for force in [&[][..], &["--force"][..]] {
        let out = up(&host, &[&["--team", "ZZTEAM0009"][..], force].concat());
        refused(
            &out,
            &[
                "--team ZZTEAM0009 was given and team ZZTEAM0001 is in effect",
                DOWN_FIRST,
            ],
        );
    }

    assert_eq!(
        build_record::read(&leases, PHONE),
        Ok(Some(was)),
        "a refusal rewrote the record of the build"
    );
    the_runner_row_is_there(&leases);
}

#[test]
fn the_prefix_a_phone_is_registered_with_is_compared_too() {
    let runner = Running::start();
    let was = built(Some("com.example.a"));
    let (host, leases) = a_phone_with_a_runner(
        "up-differs-registered",
        Some("com.example.b"),
        runner.identity(),
        Some(&was),
    );
    refused(
        &up(&host, &[]),
        &["com.example.b (registered for phone) was given and com.example.a is in effect"],
    );
    the_runner_row_is_there(&leases);
}

#[test]
fn a_value_given_for_a_runner_whose_build_left_no_record_is_refused() {
    let runner = Running::start();
    let (host, leases) = a_phone_with_a_runner("up-no-record", None, runner.identity(), None);
    refused(
        &up(&host, &["--team", "ZZTEAM0009"]),
        &[
            "started by a build that left no record of how it was signed",
            "--team ZZTEAM0009 cannot be compared",
            DOWN_FIRST,
        ],
    );
    the_runner_row_is_there(&leases);
}

#[test]
fn what_the_runner_was_built_with_and_a_runner_that_is_gone_are_not_refused() {
    let runner = Running::start();
    let was = built(Some("com.example.a"));
    let (host, _leases) = a_phone_with_a_runner("up-same", None, runner.identity(), Some(&was));
    let same = [
        "--team",
        BUILT_BY,
        "--runner-bundle-prefix",
        "com.example.a",
    ];
    let said = text(&up(&host, &same));
    assert!(said.contains(NEXT_CHECK), "{said}");
    assert!(!said.contains("is already there"), "{said}");

    // a row left by a runner that has ended names no runner to keep
    let ended = super::host_state_is_read_back::a_process_that_has_ended();
    let (host, _leases) = a_phone_with_a_runner("up-gone", None, ended, Some(&was));
    let other = ["--team", "ZZTEAM0009"];
    let said = text(&up(&host, &other));
    assert!(said.contains(NEXT_CHECK), "{said}");
    assert!(!said.contains("is already there"), "{said}");
}

/// A record written for a runner that is gone is no record of the one an
/// smix that keeps none brought up since: its team is not "in effect".
#[test]
fn a_record_of_a_runner_that_is_gone_is_not_what_a_value_is_compared_with() {
    let runner = Running::start();
    let (host, leases) = a_phone_with_a_runner("up-stale-record", None, runner.identity(), None);
    let gone = super::host_state_is_read_back::a_process_that_has_ended();
    build_record::write_for(&leases, PHONE, &built(None), &gone).expect("an older record");

    // the team the old record names, given again
    refused(
        &up(&host, &["--team", BUILT_BY]),
        &[
            "started by a build that left no record of how it was signed",
            "--team ZZTEAM0001 cannot be compared",
            DOWN_FIRST,
        ],
    );
    the_runner_row_is_there(&leases);
}

/// A runner this machine kept no record of is the machine's to answer
/// for; a value that differs from a recorded build is the caller's.
#[test]
fn a_refusal_says_whose_failure_it_is() {
    let runner = Running::start();
    let was = built(Some("com.example.a"));
    let (bare, _) = a_phone_with_a_runner("up-whose-bare", None, runner.identity(), None);
    let (kept, _) = a_phone_with_a_runner("up-whose-kept", None, runner.identity(), Some(&was));
    let mut wrong = Vec::new();
    let rows = [
        (
            &bare,
            "the runner on phone was started by a build that left no record",
            "host",
        ),
        (&kept, "the runner on phone is already there", "flow"),
    ];
    for (host, starts, cause) in rows {
        let out = up(host, &["--team", "ZZTEAM0009", "--json"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let said = super::a_json_answer_is_one_object::object(&out, starts);
        assert_eq!(said["ok"], false, "{said}");
        let message = said["message"].as_str().expect("a sentence");
        assert!(message.starts_with(starts), "{said}");
        if said["cause"] != cause {
            wrong.push(format!("{starts}: {} and not {cause}", said["cause"]));
        }
    }
    assert_eq!(wrong, Vec::<String>::new(), "whose failure each is");
    assert_eq!(rows.len(), 2);
}
