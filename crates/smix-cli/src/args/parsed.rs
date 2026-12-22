//! Command lines as this crate's tests parse them.
//!
//! clap reads the variable behind an `env =` argument while it builds the
//! command, and the tests of one binary share their variables: a line parsed
//! while another test has `SMIX_RUNNER_PORT` set to no port is refused for
//! a port the line does not name. Both functions wait for that test to end.

use std::ffi::OsString;
use std::sync::MutexGuard;

use clap::{ArgMatches, CommandFactory, Parser};

use crate::Cli;

fn no_test_sets_a_variable() -> MutexGuard<'static, ()> {
    crate::act::tests::ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The command `line` names, its first word being `smix`.
pub(crate) fn cli<I, T>(line: I) -> Result<Cli, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let _env = no_test_sets_a_variable();
    Cli::try_parse_from(line)
}

/// The matches of `line`, by the command as it ships.
pub(crate) fn matches(line: &[String]) -> Result<ArgMatches, clap::Error> {
    let _env = no_test_sets_a_variable();
    crate::outcome::with_json_everywhere(Cli::command()).try_get_matches_from(line)
}

/// The command as it ships, its help included.
pub(crate) fn command() -> clap::Command {
    let _env = no_test_sets_a_variable();
    crate::fill_secret::command_line()
}

/// What `parse` gives when it is called while the port variable is a word,
/// for long enough that a parse that does not wait reads it.
fn parsed_beside_a_bad_port(parse: impl FnOnce() -> Result<(), clap::Error>) -> Result<(), String> {
    let (tell, told) = std::sync::mpsc::channel();
    let setter = std::thread::spawn(move || {
        let _env = no_test_sets_a_variable();
        // SAFETY: the lock is held by every test that sets or reads it
        unsafe { std::env::set_var("SMIX_RUNNER_PORT", "not-a-port") };
        tell.send(()).expect("the test waits");
        std::thread::sleep(std::time::Duration::from_millis(300));
        unsafe { std::env::remove_var("SMIX_RUNNER_PORT") };
    });
    told.recv().expect("the variable is set");
    let parsed = parse().map_err(|e| e.to_string());
    setter.join().expect("the setter ended");
    parsed
}

// a window for each function: the first to wait for the lock outlasts the
// window, and the other would parse with the variable gone
#[test]
fn a_line_is_not_parsed_while_a_test_has_the_port_variable_set() {
    let up = ["smix", "runner", "up", "--device", "sim-a"];
    assert_eq!(parsed_beside_a_bad_port(|| cli(up).map(|_| ())), Ok(()));
    let line = up.map(String::from);
    assert_eq!(
        parsed_beside_a_bad_port(|| matches(&line).map(|_| ())),
        Ok(())
    );
}
