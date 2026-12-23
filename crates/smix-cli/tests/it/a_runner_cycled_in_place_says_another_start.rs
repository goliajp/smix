//! `runner cycle` on a runner that restarts inside its process and says in
//! `/health` when its service started: another start is a cycle read back,
//! the same start is a service that was not restarted.

use super::a_device_change_is_read_back::read_back;
use super::a_scope_is_taken_in_turn::smix;
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace, result_with};
use super::plain_runner::stand_in::serving;
use super::runner_down_two_live_rows::StandIn;
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

const CYCLED: &str = "0E0E0E0E-1111-2222-3333-555555555555";
const FIRST: u64 = 1_765_500_000_000;
const LATER: u64 = 1_765_500_009_000;

/// What a runner makes of one request.
enum Says {
    /// A 200 whose `/health` body says this start.
    Started(u64),
    /// The same, with the connection closed inside the body.
    CutShort(u64),
    /// The connection is closed unanswered.
    Nothing,
}

/// A runner that started at [`FIRST`], and says `then(n)` to the n-th
/// request after a `/soft-cycle`, counted from one.
fn a_runner_that(then: impl Fn(u32) -> Says + Send + 'static) -> u16 {
    a_runner_that_first(|_| Says::Started(FIRST), then)
}

/// [`a_runner_that`], saying `first(n)` to the n-th request up to and with
/// the `/soft-cycle`.
fn a_runner_that_first(
    first: impl Fn(u32) -> Says + Send + 'static,
    then: impl Fn(u32) -> Says + Send + 'static,
) -> u16 {
    serving(move |incoming| {
        let mut before_the_cycle = 0;
        let mut since_the_cycle: Option<u32> = None;
        for mut stream in incoming {
            let mut line = String::new();
            BufReader::new(&*stream)
                .read_line(&mut line)
                .expect("a request line");
            let says = match &mut since_the_cycle {
                Some(requests) => {
                    *requests += 1;
                    then(*requests)
                }
                None => {
                    before_the_cycle += 1;
                    first(before_the_cycle)
                }
            };
            if line.starts_with("POST /soft-cycle") {
                since_the_cycle = Some(0);
            }
            let (started, cut) = match says {
                Says::Started(ms) => (ms, false),
                Says::CutShort(ms) => (ms, true),
                Says::Nothing => continue,
            };
            let body = format!(r#"{{"ok":true,"startedAtMs":{started}}}"#);
            let sent = if cut { &body[..5] } else { body.as_str() };
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sent}",
                body.len()
            )
            .expect("answer");
        }
    })
}

/// The result of `runner cycle` on the runner at `port`, recorded with a
/// process that has ended and that the cycle leaves as it is.
fn cycled(label: &str, port: u16) -> serde_json::Value {
    cycled_with(label, port, |_| a_process_that_has_ended())
}

/// [`cycled`], recorded with the process `launched` in the test's directory.
fn cycled_with(
    label: &str,
    port: u16,
    launched: impl FnOnce(&Path) -> ProcIdentity,
) -> serde_json::Value {
    let (m, _) = a_workspace(label);
    let leases = LeaseDir::at(m.join("leases"));
    let launcher = launched(&m);
    let runner = Resource::Runner {
        port,
        proc: launcher.clone(),
        bundle: None,
        log: None,
    };
    smix_lease::store::add_resource(&leases, CYCLED, runner).expect("record a runner");
    smix_lease::store::set_holder(&leases, CYCLED, launcher).expect("name its holder");
    let mut c = smix(&m, &["runner", "cycle", "--runner-port", &port.to_string()]);
    c.env("HOME", &m).current_dir(&m);
    let said = result_with(c, "runner cycle", &[]);
    assert_eq!(said["before"]["pid"], said["after"]["pid"], "{said}");
    assert_eq!(said["before"]["startedAtMs"], FIRST, "{said}");
    std::fs::remove_dir_all(&m).unwrap();
    said
}

#[test]
fn another_start_in_the_same_process_is_a_cycle_read_back() {
    let said = cycled(
        "cycle-another-start",
        a_runner_that(|_| Says::Started(LATER)),
    );
    read_back(&said, Ok(()));
    assert_eq!(said["readOutcome"], "matched", "{said}");
    assert_eq!(said["after"]["startedAtMs"], LATER, "{said}");
}

/// The service answers `/soft-cycle` before it closes its port, so the
/// reads right after the answer can still reach it: the cycle's own wait
/// for the port, and the first look.
#[test]
fn the_old_service_still_answering_at_the_first_look_is_looked_past() {
    let port = a_runner_that(|request| Says::Started(if request > 2 { LATER } else { FIRST }));
    let said = cycled("cycle-late-start", port);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["startedAtMs"], LATER, "{said}");
}

#[test]
fn the_same_start_is_a_service_that_was_not_restarted() {
    let said = cycled("cycle-same-start", a_runner_that(|_| Says::Started(FIRST)));
    assert_eq!(said["readOutcome"], "differs", "{said}");
    read_back(
        &said,
        Err(&format!(
            "answers with the same start ({FIRST}) as before the cycle: its service was not restarted"
        )),
    );
    assert_eq!(said["after"]["startedAtMs"], FIRST, "{said}");
    assert!(
        said["lookedMs"].as_u64().is_some_and(|ms| ms >= 8000),
        "the start was not looked for until the bound: {said}"
    );
}

/// The old service answers the cycle's own wait for the port, and nothing
/// answers from then on.
fn a_runner_that_goes_silent() -> u16 {
    a_runner_that(|request| match request {
        1 => Says::Started(FIRST),
        _ => Says::Nothing,
    })
}

/// While the process runs the service may still be restarting, and nothing
/// was read that says it is not.
#[test]
fn a_service_that_has_not_come_back_is_not_said_to_have_failed() {
    let mut runner = None;
    let port = a_runner_that_goes_silent();
    let said = cycled_with("cycle-not-back", port, |m| {
        let started = runner.insert(StandIn::called("xcodebuild-restarting", m));
        started.proc.clone()
    });
    assert!(runner.is_some_and(|runner| runner.runs()), "{said}");
    assert_eq!(said["readOutcome"], "unread", "{said}");
    read_back(&said, Err("still runs: it may still be restarting"));
    assert_eq!(said["after"]["answers"], false, "{said}");
    assert!(
        said["lookedMs"].as_u64().is_some_and(|ms| ms >= 8000),
        "the service was not looked for until the bound: {said}"
    );
}

#[test]
fn a_service_whose_process_ended_in_the_cycle_has_failed() {
    let said = cycled("cycle-died", a_runner_that_goes_silent());
    assert_eq!(said["readOutcome"], "differs", "{said}");
    read_back(&said, Err("nothing answered /health on port"));
    assert_eq!(said["after"]["answers"], false, "{said}");
}

/// The start before the cycle is what the one after it is held against.
#[test]
fn an_answer_cut_short_before_the_cycle_is_asked_for_again() {
    let port = a_runner_that_first(
        |request| match request {
            1 => Says::CutShort(FIRST),
            _ => Says::Started(FIRST),
        },
        |_| Says::Started(LATER),
    );
    let said = cycled("cycle-cut-before", port);
    read_back(&said, Ok(()));
    assert_eq!(said["readOutcome"], "matched", "{said}");
    assert_eq!(said["before"]["startedAtMs"], FIRST, "{said}");
}

#[test]
fn an_answer_cut_short_is_asked_for_again() {
    let port = a_runner_that(|request| match request {
        1 | 2 => Says::CutShort(LATER),
        _ => Says::Started(LATER),
    });
    let said = cycled("cycle-cut-short", port);
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["startedAtMs"], LATER, "{said}");
}
