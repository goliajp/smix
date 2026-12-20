//! `runner cycle` on a runner that restarts inside its process and says in
//! `/health` when its service started: another start is a cycle read back,
//! the same start is a service that was not restarted.

use super::a_device_change_is_read_back::read_back;
use super::a_scope_is_taken_in_turn::smix;
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace, result_with};
use super::plain_runner::stand_in::serving;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::io::{BufRead, BufReader, Write};

const CYCLED: &str = "0E0E0E0E-1111-2222-3333-555555555555";
const FIRST: u64 = 1_765_500_000_000;
const LATER: u64 = 1_765_500_009_000;

/// A runner whose `/health` says it started at [`FIRST`], and from the
/// `stale + 1`th read after a `/soft-cycle` on, at `then`.
fn a_runner_that_says_its_start(then: u64, stale: u32) -> u16 {
    serving(move |incoming| {
        let mut reads_since_the_cycle: Option<u32> = None;
        for mut stream in incoming {
            let mut line = String::new();
            BufReader::new(&*stream)
                .read_line(&mut line)
                .expect("a request line");
            if line.starts_with("POST /soft-cycle") {
                reads_since_the_cycle = Some(0);
            } else if let Some(reads) = &mut reads_since_the_cycle {
                *reads += 1;
            }
            let started = match reads_since_the_cycle {
                Some(reads) if reads > stale => then,
                Some(_) | None => FIRST,
            };
            let body = format!(r#"{{"ok":true,"startedAtMs":{started}}}"#);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .expect("answer");
        }
    })
}

/// The result of `runner cycle` on the runner at `port`, recorded with a
/// process the cycle leaves as it is.
fn cycled(label: &str, port: u16) -> serde_json::Value {
    let (m, _) = a_workspace(label);
    let leases = LeaseDir::at(m.join("leases"));
    let launcher = a_process_that_has_ended();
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
        a_runner_that_says_its_start(LATER, 0),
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
    let said = cycled("cycle-late-start", a_runner_that_says_its_start(LATER, 2));
    read_back(&said, Ok(()));
    assert_eq!(said["after"]["startedAtMs"], LATER, "{said}");
}

#[test]
fn the_same_start_is_a_service_that_was_not_restarted() {
    let said = cycled("cycle-same-start", a_runner_that_says_its_start(FIRST, 0));
    assert_eq!(said["readOutcome"], "differs", "{said}");
    read_back(
        &said,
        Err(&format!(
            "answers with the same start ({FIRST}) as before the cycle: its service was not restarted"
        )),
    );
    assert_eq!(said["after"]["startedAtMs"], FIRST, "{said}");
    assert!(
        said["lookedMs"].as_u64().is_some_and(|ms| ms >= 3000),
        "the start was not looked for until the bound: {said}"
    );
}
