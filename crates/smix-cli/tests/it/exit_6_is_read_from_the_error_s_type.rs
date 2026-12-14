//! Exit 6 is read from the type of the error, never from its sentence.
//!
//! It was read from the words: a failure whose sentence held "SmixRunner
//! never answered at" exited 6, and a sentence carries what the caller
//! typed, so `wait-for` on a selector holding those words exited 6 against
//! a runner that answered every request. Read the other way round, a
//! runner that answered `/health` and then went away was said never to
//! have answered, and a port that takes the connection with no runner
//! behind it was a plain failure for every command that does not ask
//! `/health` first.

use super::a_device_change_is_read_back::Host;
use super::a_failure_says_whose_it_is::each_is_exit_6_at;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix};
use super::an_act_is_read_back::{android_runner, android_screen};
use super::plain_runner::Answer;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::process::Output;

pub(super) const HEALTH: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\
                      Content-Length: 11\r\n\r\n{\"ok\":true}";

/// The path of the request on `stream`, its head and body read to the end.
pub(super) fn asked_for(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    let _ = reader.read_line(&mut first);
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
            break;
        }
        if let Some(v) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().expect("a length");
        }
    }
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    let target = first.split_whitespace().nth(1).unwrap_or_default();
    target.split('?').next().unwrap_or_default().to_string()
}

/// A port that takes every connection, reads the request and closes with
/// no answer. It stands in for a port `adb forward` holds open with no
/// runner on the device's side. On a real forward to an Android emulator
/// with no runner on it, a connection from a client that connected and sent
/// nothing was closed by the forward 0 to 1 ms later, in each of ten reads.
fn takes_the_connection_and_never_answers() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = asked_for(&stream);
        }
    });
    port.to_string()
}

/// `smix run` of one flow on an iOS runner at `port`, with `--json`.
pub(super) fn run_on(host: &Host, port: &str) -> Output {
    let flow = host.at("ok.yaml");
    std::fs::write(&flow, "appId: jp.example.app\n---\n- tapOn: go\n").unwrap();
    let line = [
        "run",
        "--platform",
        "ios",
        "--runner-port",
        port,
        "--json",
        &flow,
    ];
    host.command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

/// `smix wait-for <selector>` on the Android runner at `port`, with `--json`.
fn waited(m: &std::path::Path, selector: &str, port: u16) -> (Option<i32>, Value) {
    let port = port.to_string();
    let line = [
        "wait-for",
        selector,
        "--timeout-ms",
        "300",
        "--platform",
        "android",
        "--runner-port",
        &port,
        "--json",
    ];
    let out = smix(m, &line)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    (out.status.code(), object(&out, &line.join(" ")))
}

#[test]
fn the_no_runner_words_typed_in_a_selector_do_not_make_a_timeout_exit_6() {
    let m = machine("typed-words");
    let (port, asked) = android_runner(&[("/tree", android_screen(json!([])))]);
    let selector = format!("text:{} this port", smix_runner_client::NEVER_ANSWERED);
    let (code, said) = waited(&m, &selector, port);
    assert!(
        !asked.methods().is_empty(),
        "the runner was never asked: {said}"
    );
    assert!(
        said["message"]
            .as_str()
            .is_some_and(|w| w.contains(smix_runner_client::NEVER_ANSWERED)),
        "the sentence does not carry what was typed, so this proves nothing: {said}"
    );
    assert_eq!(
        code,
        Some(1),
        "the runner answered every request and the wait ran out: {said}"
    );
    assert_eq!(said["code"], "TIMEOUT", "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

#[test]
fn a_port_that_takes_the_connection_and_never_answers_is_exit_6_from_every_command() {
    let m = machine("open-port-no-runner");
    let walked = each_is_exit_6_at(&m, takes_the_connection_and_never_answers);
    // the commands that send their first request without asking `/health`
    assert_eq!(walked, 18);
    std::fs::remove_dir_all(&m).unwrap();
}

/// The calls that ask `/health` before a command's first request, in the
/// shipped code under `dir`: a file's path and how many it holds.
fn asks_for_health_first(dir: &str) -> (usize, Vec<(String, usize)>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let (mut read, mut found) = (0, Vec::new());
    for (path, body) in super::source_tree::files(&root, "rs") {
        read += 1;
        let shipped = body.split("#[cfg(test)]").next().expect("a first part");
        let calls = shipped.matches(".ensure_reachable(").count()
            + shipped.matches("App::connect_to_runner").count();
        if calls > 0 {
            let file = path.strip_prefix(&root).unwrap().display().to_string();
            found.push((file, calls));
        }
    }
    found.sort();
    (read, found)
}

#[test]
fn the_other_commands_are_exit_6_too_on_a_port_that_takes_the_connection_and_never_answers() {
    // no command of this crate asks `/health` itself: the flow runner
    // does, for `smix run`, and every other command's first request is
    // the one it is for
    let (read, here) = asks_for_health_first("src");
    assert!(read > 200, "only {read} source files were read");
    assert_eq!(here, Vec::<(String, usize)>::new());
    let (_, flow_runner) = asks_for_health_first("../smix-adapter-maestro/src");
    assert_eq!(flow_runner, [("entry/prepare.rs".to_string(), 2)]);

    let walked = super::a_failure_says_whose_it_is::each_other_command_is_exit_6_at(
        "open-port-others",
        takes_the_connection_and_never_answers,
    );
    assert_eq!(
        (walked.sent, walked.by_name, walked.asks_nothing),
        (9, 2, 5)
    );
    // with the 18 walked by name above, 26 command lines send their first
    // request without asking `/health`; the ninth here is `smix run`
    assert_eq!(walked.not_asking_health_first, 8);
}

#[test]
fn a_wait_whose_look_the_runner_answered_500_is_that_failure_and_not_a_timeout() {
    let m = machine("wait-500");
    let (port, asked) = android_runner(&[(
        "/tree",
        Answer::new("500 Internal Server Error", "the reader is closed"),
    )]);
    let (code, said) = waited(&m, "id:row_9", port);
    assert!(
        asked.methods().iter().any(|m| m.ends_with("/tree")),
        "the tree was never asked for: {:?}",
        asked.methods()
    );
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["code"], "DRIVER_ERROR", "{said}");
    let message = said["message"].as_str().expect("a sentence");
    assert!(
        message.contains("returned status 500: the reader is closed"),
        "{said}"
    );
    assert!(!message.contains("timeout"), "{said}");
    assert!(said.get("found").is_none(), "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command line's name: its leading words, up to the first that is a
/// selector, a path, a value or a flag.
fn command_name(line: &[&str]) -> String {
    line.iter()
        .take_while(|w| {
            w.starts_with(|c: char| c.is_ascii_lowercase())
                && w.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        })
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The command lines the device measurement of a port with no runner
/// behind it sends, read from between its two markers.
fn measured_lines() -> Vec<String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/dev/lib/read-back-measure-android.sh");
    let script = std::fs::read_to_string(&path).expect("the measurement script reads");
    let (_, rest) = script
        .split_once("# no-health-lines: begin\n")
        .expect("the opening marker");
    let (between, _) = rest
        .split_once("# no-health-lines: end\n")
        .expect("the closing marker");
    between
        .lines()
        .filter_map(|l| l.trim().strip_prefix('\'')?.strip_suffix('\''))
        .map(str::to_string)
        .collect()
}

#[test]
fn the_device_measurement_walks_the_same_26_lines() {
    use super::a_failure_says_whose_it_is::{
        asks_health_first, files_that_resolve_a_runner_port, lines_that_ask_a_runner,
    };
    use super::runner_command_lines::{Paths, Placed, placed};
    let by_name: Vec<String> = lines_that_ask_a_runner()
        .iter()
        .map(|l| command_name(l))
        .collect();
    assert_eq!(by_name.len(), 18, "{by_name:?}");
    let paths = Paths {
        out: "/out.json",
        baseline: "/baseline.json",
        flow: "/ok.yaml",
        shot: "/shot.png",
    };
    let mut others = Vec::new();
    for (file, _) in files_that_resolve_a_runner_port() {
        match placed(&file, &paths) {
            Placed::ByName | Placed::AsksNothing => {}
            Placed::Sent(lines) if !asks_health_first(&file) => {
                others.extend(lines.iter().map(|l| command_name(l)));
            }
            Placed::Sent(_) => {}
        }
    }
    assert_eq!(others.len(), 8, "{others:?}");
    let want: std::collections::BTreeSet<String> = by_name.into_iter().chain(others).collect();
    assert_eq!(want.len(), 26, "two command lines share a name: {want:?}");

    let lines = measured_lines();
    let said: Vec<String> = lines
        .iter()
        .map(|l| command_name(&l.split(' ').collect::<Vec<_>>()))
        .collect();
    assert_eq!(
        said.len(),
        26,
        "the measurement sends {} lines: {said:?}",
        said.len()
    );
    let said: std::collections::BTreeSet<String> = said.into_iter().collect();
    assert_eq!(
        said, want,
        "the measurement and the test walk different commands"
    );
}
