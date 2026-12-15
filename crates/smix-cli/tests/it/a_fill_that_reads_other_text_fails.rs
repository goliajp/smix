//! The CLI reports the runner's reading and its outcome.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::json;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json as value};
use std::path::Path;
use std::process::Output;

#[path = "a_named_fill_says_how_focus_was_judged.rs"]
mod focus;
#[path = "a_fill_hides_secret_and_long_readings.rs"]
mod shown;

fn fill(platform: &str, selector: &str, port: u16, flags: &[&str], env: &[(&str, &str)]) -> Output {
    let m = machine("fill-reading");
    let p = port.to_string();
    let mut line = vec![
        "fill",
        selector,
        "--platform",
        platform,
        "--runner-port",
        &p,
        "--json",
    ];
    line.extend_from_slice(flags);
    smix(&m, &line)
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT")
        .envs(env.iter().copied())
        .output()
        .expect("smix runs")
}

fn focused(platform: &str, body: Value, flags: &[&str], env: &[(&str, &str)]) -> (Output, Asked) {
    let route = if platform == "ios" {
        "/fill"
    } else {
        "/input-text"
    };
    let (port, asked) = runner(
        &[(route, json(body))],
        Answer::new("404 Not Found", "unexpected route"),
    );
    (fill(platform, "focused", port, flags, env), asked)
}

fn matched(held: usize) -> Value {
    value!({
        "ok": true, "readOutcome": "matched", "masked": false, "identifiedBy": "node",
        "beforeLength": 0, "heldLength": held
    })
}

fn differs(typed: usize, read: &str, masked: bool) -> Value {
    value!({
        "ok": false, "error": "text_did_not_land", "readOutcome": "differs", "masked": masked,
        "typedLength": typed, "heldText": read, "heldLength": read.chars().count(),
        "beforeLength": 0, "identifiedBy": "node",
    })
}

fn said(out: &Output, status: i32) -> Value {
    assert_eq!(out.status.code(), Some(status), "{}", text(out));
    object(out, "fill")
}

fn warnings(out: &Output) -> usize {
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|line| line.starts_with("warning:"))
        .count()
}

#[test]
fn a_matched_read_verifies_fill_on_both_platforms() {
    for platform in ["ios", "android"] {
        let (out, asked) = focused(platform, matched(5), &["--text", "hello"], &[]);
        let result = said(&out, 0);
        assert_eq!(result["verified"], true, "{platform}: {result}");
        assert_eq!(result["readOutcome"], "matched", "{platform}: {result}");
        assert_eq!(result["after"], value!({ "chars": 5, "masked": false }));
        assert_eq!(result["before"], value!({ "chars": 0, "masked": false }));
        assert_eq!(result["identifiedBy"], "node");
        let calls = asked.methods();
        assert_eq!(
            calls,
            [if platform == "ios" {
                "POST /fill"
            } else {
                "POST /input-text"
            }]
        );
    }
}

#[test]
fn a_differing_plain_read_fails_and_prints_the_reading_whole() {
    for (input, read) in [
        ("hello", "HELLO"),
        ("hel", "hello"),
        ("hello", "hellohello"),
        ("5551234", "555-1234"),
    ] {
        let (out, _) = focused(
            "ios",
            differs(input.len(), read, false),
            &["--text", input],
            &[],
        );
        let result = said(&out, 1);
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(result["cause"], "app", "{result}");
        assert_eq!(result["readOutcome"], "differs", "{result}");
        assert_eq!(result["verb"], "fill", "{result}");
        assert_eq!(result["code"], "ASSERTION_FAILED", "{result}");
        assert_eq!(result["read"], read, "{result}");
        assert_eq!(
            result["after"],
            value!({ "chars": read.len(), "masked": false })
        );
        assert!(result.get("lastReads").is_none(), "{result}");
        let transcript = text(&out);
        assert!(transcript.matches(read).count() >= 1, "{transcript}");
        assert_eq!(transcript.matches("***").count(), 0, "{transcript}");
        if input == "5551234" {
            assert_eq!(transcript.matches(input).count(), 0, "{transcript}");
        }
    }
}

#[test]
fn a_differing_masked_read_says_both_lengths_and_no_bullets() {
    let (out, _) = focused("ios", differs(5, "•••", true), &["--text", "hello"], &[]);
    let result = said(&out, 1);
    assert_eq!(result["read"], value!({ "chars": 3 }));
    assert_eq!(result["after"], value!({ "chars": 3, "masked": true }));
    let message = result["message"].as_str().expect("a failure sentence");
    assert!(message.contains("differs from the input"), "{message}");
    assert_eq!(message.matches("3 characters").count(), 1, "{message}");
    assert_eq!(message.matches("5 were typed").count(), 1, "{message}");
    let transcript = text(&out);
    assert_eq!(transcript.matches('•').count(), 0, "{transcript}");
}

#[test]
fn fill_can_end_unread_and_only_a_changing_read_gives_two_values() {
    let mut left = unread("field_left");
    left["status"] = "field_left".into();
    for (platform, body, warning_count) in [
        ("ios", unread("no_value"), 0),
        ("ios", unread("read_failed"), 0),
        ("android", left, 0),
        ("ios", value!({"ok": true}), 1),
    ] {
        let (out, asked) = focused(platform, body, &["--text", "hello"], &[]);
        let result = said(&out, 0);
        assert_eq!(result["verified"], false, "{result}");
        assert_eq!(result["readOutcome"], "unread", "{result}");
        assert!(
            result["why"].as_str().is_some_and(|why| !why.is_empty()),
            "{result}"
        );
        assert_eq!(warnings(&out), warning_count, "{}", text(&out));
        assert!(result.get("lastReads").is_none(), "{result}");
        if warning_count == 1 {
            assert_eq!(asked.methods(), ["POST /fill"]);
            assert!(
                result.get("before") == Some(&Value::Null)
                    && result.get("after") == Some(&Value::Null),
                "{result}"
            );
            assert!(result["warning"].is_string(), "{result}");
        }
    }
    for (masked, reads) in [
        (false, value!(["ab", "abc"])),
        (true, value!([{ "chars": 2 }, { "chars": 3 }])),
    ] {
        let (out, _) = focused(
            "ios",
            value!({
                "ok": true, "readOutcome": "unread", "unreadBecause": "still_changing",
                "masked": masked, "previousText": "ab", "previousLength": 2, "heldText": "abc", "heldLength": 3,
            }),
            &["--text", "hello"],
            &[],
        );
        let result = said(&out, 0);
        assert_eq!(result["readOutcome"], "unread", "{result}");
        assert_eq!(result["lastReads"], reads, "{result}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout)
                .matches("\"lastReads\"")
                .count(),
            1
        );
        assert!(result.get("read").is_none(), "{result}");
    }
}

fn unread(reason: &str) -> Value {
    value!({ "ok": true, "readOutcome": "unread", "unreadBecause": reason })
}

#[test]
fn an_expected_read_can_come_from_a_flag_or_secret_environment_variable() {
    let expected = "555-1234";
    let env = [("SMIX_IT_FILL_READS", expected)];
    for (platform, flag, arg, secret) in [
        ("ios", "--reads", expected, false),
        ("android", "--reads-env", "SMIX_IT_FILL_READS", true),
    ] {
        let mut flags = vec!["--text", "5551234", flag, arg];
        let mut body = matched(expected.len());
        if platform == "android" {
            flags.push("--set-text");
            body["method"] = "setText".into();
        }
        let (out, asked) = focused(platform, body, &flags, &env);
        assert_eq!(said(&out, 0)["readOutcome"], "matched");
        let calls = asked.lock().expect("calls");
        assert_eq!(calls.len(), 1, "{calls:?}");
        if platform == "android" {
            assert_eq!(calls[0].0, "/input-text");
            assert_eq!(calls[0].1["method"], "setText", "{calls:?}");
        } else {
            assert_eq!(calls[0].0, "/fill");
        }
        assert_eq!(calls[0].1["reads"], expected, "{calls:?}");
        assert_eq!(
            calls[0].1["secret"].as_bool().unwrap_or(false),
            secret,
            "{calls:?}"
        );
    }
    let (out, asked) = focused(
        "ios",
        matched(8),
        &[
            "--text",
            "5551234",
            "--reads",
            expected,
            "--reads-env",
            "SMIX_IT_FILL_READS",
        ],
        &env,
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert_eq!(asked.methods().len(), 0);
    let transcript = text(&out);
    assert!(
        transcript.contains("--reads") && transcript.contains("--reads-env"),
        "{transcript}"
    );
    assert_eq!(transcript.matches(expected).count(), 0, "{transcript}");
}

#[test]
fn fill_does_not_read_after_typing_in_the_cli() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = crate::source_tree::files(&root, "rs");
    assert!(src.len() > 100);
    let read_back = src
        .iter()
        .find(|(path, _)| *path == root.join("act/read_back.rs"))
        .expect("read_back.rs");
    assert_eq!(read_back.1.matches("fn hit_check(").count(), 1);
    for retired in ["field_after_typing", "typed_read_back"] {
        assert_eq!(
            src.iter()
                .map(|(_, source)| source.matches(retired).count())
                .sum::<usize>(),
            0,
            "{retired}"
        );
    }
}

#[test]
fn a_field_left_full_fails_and_says_nothing_was_typed() {
    let body = value!({
        "ok": false, "error": "field_not_empty", "readOutcome": "unread", "beforeLength": 7,
        "remainsLength": 5, "remainsText": "still", "masked": false, "clears": 2,
    });
    let (out, _) = focused("ios", body, &["--text", "hello"], &[]);
    let result = said(&out, 1);
    assert_eq!(result["code"], "ASSERTION_FAILED", "{result}");
    assert_eq!(result["readOutcome"], "unread", "{result}");
    assert_eq!(result["read"], "still", "{result}");
    assert_eq!(result["after"], value!({ "chars": 5, "masked": false }));
    assert!(text(&out).contains("nothing was typed"), "{result}");
}
