//! A field whose identifier mirrors what it holds names the secret: when
//! the runner says that such a field held the focus, `smix fill` and
//! `smix run` print its kind and never its name, on any stream or in any
//! file they write.

use super::a_chain_hit_is_said_the_same_everywhere::{landed, screen};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::json;
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::{Answer, runner};
use serde_json::{Value, json as value};
use std::path::Path;
use std::process::{Command, Output};

pub(super) const SECRET: &str = "hunter2-marker";

/// The secret, another case of it, and a piece of it.
pub(super) const SAID: [&str; 3] = [SECRET, "HUNTER2-Marker", "nter2-mark"];

fn held(by: &str) -> Value {
    value!({ "identifier": by, "type": "searchField", "frame": [0.0, 0.0, 1.0, 1.0] })
}

fn refused(by: &str) -> Value {
    value!({ "ok": false, "error": "focus_not_in_target", "tappedTakesText": true,
        "waitedMs": 6000, "focused": held(by) })
}

pub(super) fn forced(by: &str) -> Value {
    value!({ "ok": true, "readOutcome": "unread", "unreadBecause": "focus_not_judged",
        "focusJudged": "elsewhere", "typedLength": 14, "focused": held(by) })
}

/// `smix fill` of the secret into `Email`, whose identifier is `named`, on a
/// runner that answers `body`.
fn fill(named: &str, body: Value, more: &[&str]) -> Output {
    let paths = [
        ("/tree", field(value!({ "identifier": named }))),
        ("/tap-at-norm-coord", landed(named)),
        ("/fill", json(body)),
    ];
    let (port, _) = runner(&paths, Answer::new("404 Not Found", ""));
    let port = port.to_string();
    let line = ["fill", "text:Email", "--platform", "ios", "--runner-port"];
    let line = [&line[..], &[&port, "--text-env", "TYPED"], more].concat();
    let m = machine("secret-name");
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env("TYPED", SECRET)
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
    out
}

pub(super) fn no_secret(shown: &str, said: &str) {
    let shown = shown.to_lowercase();
    assert!(!shown.contains(&said.to_lowercase()), "{said}: {shown}");
}

fn message(out: &Output) -> String {
    let failure = object(out, "fill");
    failure["message"].as_str().expect("a message").to_string()
}

#[test]
fn a_refused_fill_says_the_kind_of_what_held_the_focus_and_not_its_name() {
    let mut walked = 0;
    for said in SAID {
        let out = fill(said, refused(said), &["--json"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        no_secret(&text(&out), said);
        assert!(message(&out).contains(r#"searchField "***""#));

        let out = fill(said, refused(said), &[]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        no_secret(&text(&out), said);
        assert!(text(&out).contains("searchField"), "{}", text(&out));
        walked += 1;
    }
    assert_eq!(walked, 3);

    // a name that is not the secret is said
    let out = fill("email", refused("other"), &["--json"]);
    assert!(message(&out).contains(r#"searchField "other""#));
}

#[test]
fn a_forced_fill_says_the_kind_of_what_held_the_focus_and_not_its_name() {
    let mut walked = 0;
    for said in SAID {
        for json in [true, false] {
            let more: &[&str] = if json {
                &["--force-key-events", "--json"]
            } else {
                &["--force-key-events"]
            };
            let out = fill(said, forced(said), more);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out));
            let shown = text(&out);
            no_secret(&shown, said);
            assert!(shown.contains("typed with --force-key-events"), "{shown}");
            assert!(shown.contains("it was in searchField"), "{shown}");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);

    let out = fill("email", forced("other"), &["--force-key-events"]);
    assert!(text(&out).contains("it was in searchField \"other\""));
}

/// Every file under `dir`, read as text, and how many there were.
fn written(dir: &Path) -> (String, usize) {
    let (mut all, mut files) = (String::new(), 0);
    for entry in std::fs::read_dir(dir).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            let (more, n) = written(&path);
            all.push_str(&more);
            files += n;
        } else {
            let bytes = std::fs::read(&path).expect("a file");
            all.push_str(&String::from_utf8_lossy(&bytes));
            files += 1;
        }
    }
    (all, files)
}

const FLOW: &str = "appId: jp.example.app\n---\n- inputText: { id: email, secret: E2E_PW }\n";

/// `smix run` of [`FLOW`] on a runner whose touch lands on `hit` and whose
/// `/fill` answers `body`.
pub(super) fn flow(host: &Host, hit: &str, body: &Value, report: &str, more: &[&str]) -> Command {
    let health = value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = value!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", json(health)),
        ("/session/open", json(session)),
        ("/tree", screen(&["email"])),
        ("/tap-at-norm-coord", landed(hit)),
        ("/fill", json(body.clone())),
    ];
    let (port, _) = runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let (port, path) = (port.to_string(), host.at("flow.yaml"));
    std::fs::write(&path, FLOW).expect("write the flow");
    let (env, debug) = (format!("E2E_PW={SECRET}"), host.at("debug"));
    let line = [
        &["run", "--platform", "ios", "--runner-port", &port, report][..],
        &["--env", &env, "--debug-output", &debug],
        more,
        &[&path],
    ]
    .concat();
    let mut run = host.command(&line);
    run.env_remove("SMIX_RUNNER_PORT");
    run
}

#[test]
fn a_flow_writes_the_kind_of_what_held_the_focus_and_not_its_name() {
    let mut walked = 0;
    for said in SAID {
        for (body, more, passes) in [
            (refused(said), &[][..], false),
            (forced(said), &["--force-key-events"][..], true),
        ] {
            for report in ["--json", "--junit"] {
                let host = Host::new("secret-name-run");
                let out = flow(&host, "email", &body, report, more)
                    .output()
                    .expect("smix runs");
                let shown = text(&out);
                assert_eq!(out.status.success(), passes, "{shown}");
                no_secret(&shown, said);
                assert!(shown.contains("searchField"), "{shown}");
                let debug = host.at("debug");
                for dir in [Path::new(&debug), &host.machine] {
                    let (all, files) = written(dir);
                    assert!(files > 0, "{}", dir.display());
                    no_secret(&all, said);
                }
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 12);
}
