//! A page another server gave in a runner's place repeats what was sent:
//! cut inside a secret, or with the secret's characters escaped, it shows
//! none of it where a run or `smix fill` says how it failed, and its other
//! words stay.

use super::a_chain_hit_is_said_the_same_everywhere::{landed, said, screen, stderr};
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::json;
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::{Answer, runner};
use serde_json::{Value, json as value};
use std::process::Output;

const SECRET: &str = "hunter2-marker";
const QUOTED: &str = r#"pa"ss-word1"#;

/// What every page begins with. `"error":"not_found"` is a word the runner
/// gives before any key is sent, so a page that holds it is not left out of
/// a failure for being about a secret.
const LEAD: &str = r#"<html>bad gateway {"error":"not_found","request":""#;

/// A page whose 200th character is `shown` characters into the secret.
fn cut_page(shown: usize) -> (String, String) {
    let pad = "=".repeat(200 - LEAD.len() - shown);
    (
        format!("{LEAD}{pad}{SECRET}-2 end</body></html>"),
        format!("{LEAD}{pad}***…"),
    )
}

/// A page short enough to be kept whole, the secret written as in JSON.
fn escaped_page() -> (String, String) {
    (
        format!(r#"{LEAD}[pa\"ss-word1]"}}</html>"#),
        format!(r#"{LEAD}[***]"}}</html>"#),
    )
}

fn no_beginning(shown: &str, what: &str) {
    for part in ["hunter2-ma", r#"pa\"ss"#, "hun", "ss-word"] {
        assert!(!shown.contains(part), "{what}: {shown}");
    }
}

/// `smix run` of a flow that types the secret and then runs `second`, whose
/// `/fill` gets `page`.
fn run(host: &Host, second: &str, (secret, page): (&str, &str), report: &str) -> Output {
    let typed = value!({ "ok": true, "readOutcome": "matched", "focusJudged": "in",
        "typedLength": secret.len(), "heldLength": secret.len() });
    let health = value!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = value!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", json(health)),
        ("/session/open", json(session)),
        ("/tree", screen(&["email"])),
        ("/tap-at-norm-coord", landed("email")),
        ("/fill", json(typed)),
        ("/fill", Answer::new("502 Bad Gateway", page)),
    ];
    let (port, _) = runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#));
    let (port, path) = (port.to_string(), host.at("flow.yaml"));
    let first = "- inputText: { id: email, secret: E2E_PW }\n";
    let flow = format!("appId: jp.example.app\n---\n{first}{second}\n");
    std::fs::write(&path, flow).expect("write the flow");
    let (env, debug) = (format!("E2E_PW={secret}"), host.at("debug"));
    let line = [
        &["run", "--platform", "ios", "--runner-port", &port, report][..],
        &["--env", &env, "--debug-output", &debug, &path],
    ]
    .concat();
    let mut run = host.command(&line);
    run.env_remove("SMIX_RUNNER_PORT");
    run.output().expect("smix runs")
}

/// The line a failed run prints about itself.
fn error_line(out: &Output) -> String {
    let err = stderr(out);
    let lines: Vec<&str> = err.lines().filter(|l| l.starts_with("error: ")).collect();
    assert_eq!(lines.len(), 1, "{err}");
    lines[0].to_string()
}

fn unescaped(xml: &str) -> String {
    [
        ("&quot;", "\""),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&apos;", "'"),
    ]
    .iter()
    .fold(xml.to_string(), |xml, (from, to)| xml.replace(from, to))
    .replace("&amp;", "&")
}

/// What stands between `from` and the next `to`.
fn between(whole: &str, from: &str, to: &str) -> String {
    let (_, rest) = whole.split_once(from).expect(from);
    rest.split_once(to).expect(to).0.to_string()
}

const CONTAINS_IT: &str = r#"- inputText: { id: email, text: "${E2E_PW}-2" }"#;
const IS_IT: &str = "- inputText: { id: email, secret: E2E_PW }";
const REPEATED: &str =
    "- repeat: { times: 1, commands: [{ inputText: { id: email, text: \"${E2E_PW}-2\" } }] }";

#[test]
fn a_failed_run_says_no_beginning_of_a_secret_on_any_surface() {
    let cut = cut_page("hunter2-ma".len());
    let escaped = escaped_page();
    let mut walked = 0;
    for (second, secret, (page, left)) in [
        (CONTAINS_IT, SECRET, &cut),
        (IS_IT, SECRET, &cut),
        (REPEATED, SECRET, &cut),
        (IS_IT, QUOTED, &escaped),
    ] {
        for report in ["--json", "--junit"] {
            let host = Host::new("last-words");
            let out = run(&host, second, (secret, page), report);
            assert!(!out.status.success(), "{}", text(&out));
            let summary = std::fs::read(host.dir.path().join("debug/run-summary.json"));
            let summary: Value =
                serde_json::from_slice(&summary.expect("run-summary.json")).expect("json");
            let top = summary["error"].as_str().expect("an error").to_string();
            let mut shown = vec![("stderr", error_line(&out)), ("run-summary.json", top)];
            if report == "--json" {
                let message = said(&out)["failure"]["message"].clone();
                shown.push(("json", message.as_str().expect("a message").to_string()));
            } else {
                let xml = String::from_utf8(out.stdout).expect("text");
                let attribute = between(&xml, " message=\"", "\">");
                shown.push(("junit attribute", unescaped(&attribute)));
                shown.push(("junit cdata", between(&xml, "<![CDATA[", "]]>")));
            }
            for (surface, shown) in shown {
                let what = format!("{surface} of {second}");
                no_beginning(&shown, &what);
                assert!(shown.contains(left.as_str()), "{what}: {shown}");
                assert!(shown.contains("step 2 ("), "{what}: {shown}");
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 4 * 7);
}

/// `smix fill` of `secret`, whose `/fill` gets `page`.
fn fill(secret: &str, page: &str, more: &[&str]) -> Output {
    let paths = [
        ("/tree", field(value!({ "identifier": "email" }))),
        ("/tap-at-norm-coord", landed("email")),
        ("/fill", Answer::new("502 Bad Gateway", page)),
    ];
    let (port, _) = runner(&paths, Answer::new("404 Not Found", ""));
    let port = port.to_string();
    let line = ["fill", "text:Email", "--platform", "ios", "--runner-port"];
    let line = [&line[..], &[&port, "--text-env", "TYPED"], more].concat();
    let m = machine("last-words-fill");
    let out = smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env("TYPED", secret)
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
    out
}

#[test]
fn a_failed_fill_says_no_beginning_of_a_secret() {
    let mut walked = 0;
    for (secret, (page, left)) in [
        (SECRET, cut_page("hunter2-ma".len())),
        (SECRET, cut_page("hun".len())),
        (QUOTED, escaped_page()),
    ] {
        let out = fill(secret, &page, &[]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        no_beginning(&text(&out), "text");
        assert!(text(&out).contains(&left), "{}", text(&out));

        let out = fill(secret, &page, &["--json"]);
        no_beginning(&text(&out), "json");
        let failure = object(&out, "fill");
        let message = failure["message"].as_str().expect("a message");
        assert!(message.contains(&left), "{message}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}
