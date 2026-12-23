//! `smix run --log-file` naming a fifo or a directory is refused before
//! anything runs, as the command line's fault. A tail seeks to the end of
//! its file, which neither has: the run read nothing from it, and every
//! `expect: signal` after it reported a line never seen. A fifo nobody
//! writes to also blocks whoever opens it.
//!
//! The device is a made-up iPhone on an isolated machine directory, and
//! the runner port is one nobody listens on.

use super::a_json_answer_is_one_object::object;
use super::a_phone_s_app_log_is_refused_before_the_run::{host, run};
use super::a_scope_is_taken_in_turn::text;

const USAGE: i32 = 2;
const REFUSED: &str = "--log-file tails a regular file from its end";

#[test]
fn a_fifo_or_a_directory_is_a_usage_error_that_names_the_path() {
    let host = host("log-file-of-another-kind");
    let fifo = host.at("log.fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "mkfifo: {made}");
    let directory = host.at("logs");
    std::fs::create_dir(&directory).unwrap();
    let good = host.at("good.log");
    std::fs::write(&good, "").unwrap();

    for (path, kind) in [
        (&fifo, "a fifo (a named pipe)"),
        (&directory, "a directory"),
    ] {
        // the second of two, so each path typed is looked at
        let out = run(&host, &["--log-file", &good, "--log-file", path]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(USAGE), "{said}");
        assert!(
            said.contains(&format!("{REFUSED}, and {path} is {kind}")),
            "{said}"
        );
        assert!(
            said.contains("Instead: write the log to a regular file"),
            "{said}"
        );

        let json = run(&host, &["--log-file", path, "--json"]);
        assert_eq!(json.status.code(), Some(USAGE), "{}", text(&json));
        let answer = object(&json, "run --log-file on no regular file");
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(answer["cause"], "flow", "{answer}");
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(error.contains(path.as_str()), "{answer}");
    }
}

/// `--metro-log-url file://` is refused the same way: a fifo nobody writes
/// to kept the run from ending after it had answered.
#[test]
fn a_metro_log_file_that_is_no_regular_file_is_refused_too() {
    let host = host("metro-log-file-of-another-kind");
    let fifo = host.at("metro.fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo runs");
    assert!(made.success(), "mkfifo: {made}");
    let url = format!("file://{fifo}");
    let out = run(&host, &["--metro-log-url", &url]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert!(
        said.contains(&format!(
            "--metro-log-url file:// tails a regular file from its end, and {fifo} is a fifo (a named pipe)"
        )),
        "{said}"
    );
    let json = run(&host, &["--metro-log-url", &url, "--json"]);
    assert_eq!(json.status.code(), Some(USAGE), "{}", text(&json));
    let answer = object(&json, "run --metro-log-url on no regular file");
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["cause"], "flow", "{answer}");
    let good = host.at("metro.log");
    std::fs::write(&good, "").unwrap();
    let out = run(&host, &["--metro-log-url", &format!("file://{good}")]);
    assert_ne!(out.status.code(), Some(USAGE), "{}", text(&out));
}

/// The premise: a file that is there, and one that is not there yet, get
/// the same run past the refusal to the runner nobody answers for.
#[test]
fn a_regular_file_and_one_that_is_not_there_yet_are_not_refused() {
    let host = host("log-file-regular-or-not-yet");
    let there = host.at("there.log");
    std::fs::write(&there, "a line\n").unwrap();
    for path in [there, host.at("not-there-yet.log")] {
        let out = run(&host, &["--log-file", &path]);
        let said = text(&out);
        assert_ne!(out.status.code(), Some(USAGE), "{said}");
        assert!(!said.contains(REFUSED), "{said}");
    }
}
