//! The tap a fill makes for the focus can miss, and what that says names the
//! element aimed at and the ones under the touch: a declared secret in those
//! names is masked in the failure and in the warning `SMIX_TAP_HIT_MISMATCH`
//! makes of it, and a text that is no secret leaves them readable.

use super::a_chain_hit_is_said_the_same_everywhere::landed;
use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_secret_in_a_field_s_name_is_masked::{SAID, SECRET, flow, forced, no_secret};
use super::an_act_is_read_back::json;
use super::an_act_is_read_from_the_tree::field;
use super::plain_runner::{Answer, runner};
use serde_json::{Value, json as value};
use std::process::Output;

const MISSED: &str = "tap did not land where it aimed: aimed at";

/// `smix fill` of `typed`, a secret or not, into `selector`, whose identifier
/// is `named`, on a runner whose touch answers `touch`.
fn fill(
    selector: &str,
    named: &str,
    touch: Answer,
    (typed, secret): (&str, bool),
    warn: bool,
    more: &[&str],
) -> Output {
    let paths = [
        ("/tree", field(value!({ "identifier": named }))),
        ("/tap-at-norm-coord", touch),
        ("/fill", json(forced("other"))),
    ];
    let (port, _) = runner(&paths, Answer::new("404 Not Found", ""));
    let port = port.to_string();
    let line = ["fill", selector, "--platform", "ios", "--runner-port"];
    let (how, what) = if secret {
        ("--text-env", "TYPED")
    } else {
        ("--text", typed)
    };
    let line = [&line[..], &[&port, how, what, "--force-key-events"], more].concat();
    let m = machine("missed-fill");
    let mut command = smix(&m, &line);
    command.env_remove("SMIX_DEVICE").env("TYPED", typed);
    if warn {
        command.env("SMIX_TAP_HIT_MISMATCH", "warn");
    } else {
        command.env_remove("SMIX_TAP_HIT_MISMATCH");
    }
    let out = command.output().expect("smix runs");
    std::fs::remove_dir_all(&m).expect("the test's own machine directory");
    out
}

#[test]
fn a_warning_of_a_missed_tap_says_the_secret_in_no_name() {
    let mut walked = 0;
    for said in SAID {
        for (named, hit) in [(said, "other"), ("email", said)] {
            for more in [&[][..], &["--json"][..]] {
                let typed = (SECRET, true);
                let out = fill("text:Email", named, landed(hit), typed, true, more);
                let shown = text(&out);
                assert_eq!(out.status.code(), Some(0), "{shown}");
                no_secret(&shown, said);
                assert!(shown.contains(MISSED), "{shown}");
                assert!(shown.contains(r#"id="***""#), "{shown}");
                let other = if hit == said { "email" } else { hit };
                assert!(shown.contains(&format!("id=\"{other}\"")), "{shown}");
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 12);
}

#[test]
fn a_failure_of_a_missed_tap_says_the_secret_in_no_name() {
    let mut walked = 0;
    for said in SAID {
        for (named, hit) in [(said, "other"), ("email", said)] {
            let typed = (SECRET, true);
            let out = fill("text:Email", named, landed(hit), typed, false, &[]);
            let shown = text(&out);
            assert_eq!(out.status.code(), Some(1), "{shown}");
            no_secret(&shown, said);
            assert!(shown.contains(MISSED) && shown.contains(r#"id="***""#));

            let out = fill("text:Email", named, landed(hit), typed, false, &["--json"]);
            no_secret(&text(&out), said);
            let failure = object(&out, "fill");
            assert_eq!(failure["code"], "TAP_MISSED", "{failure}");
            for part in ["message", "hint"] {
                let part = failure[part].as_str().expect("words");
                assert!(part.contains(r#"id="***""#), "{part}");
            }
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[test]
fn a_refused_touch_says_the_secret_in_no_name() {
    let mut walked = 0;
    for (error, saw) in [
        ("target_gone_before_touch", "id=nter2-mark < \"Row\""),
        (
            "target_moved_before_touch",
            "id=nter2-mark is at (1,2 3×4), not (5,6 3×4)",
        ),
    ] {
        let refused = value!({ "error": error, "saw": saw }).to_string();
        let touch = Answer::new("409 Conflict", refused);
        let out = fill(
            "text:Email",
            "nter2-mark",
            touch,
            (SECRET, true),
            false,
            &[],
        );
        let shown = text(&out);
        assert_eq!(out.status.code(), Some(1), "{shown}");
        no_secret(&shown, "nter2-mark");
        assert!(shown.contains(r#"id="***""#), "{shown}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_text_that_is_no_secret_leaves_the_names_readable() {
    let typed = ("my-email@x.jp", false);
    let missed = landed("my-email");
    let out = fill(
        "id:email",
        "email",
        missed.clone(),
        typed,
        false,
        &["--json"],
    );
    let failure = object(&out, "fill");
    assert_eq!(failure["code"], "TAP_MISSED", "{failure}");
    let message = failure["message"].as_str().expect("a message");
    assert!(message.contains(r#"id="email""#), "{message}");
    assert!(message.contains(r#"id="my-email""#), "{message}");

    let out = fill("id:email", "email", missed, typed, true, &[]);
    let shown = text(&out);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains(r#"aimed at id="email""#), "{shown}");

    let out = fill(
        "id:mail",
        "email",
        landed("email"),
        typed,
        false,
        &["--json"],
    );
    let failure = object(&out, "fill");
    assert_eq!(failure["code"], "ELEMENT_NOT_FOUND", "{failure}");
    let message = failure["message"].as_str().expect("a message");
    assert!(message.contains(r#"{ id="mail" }"#), "{message}");
    let ids: Vec<&Value> = failure["visibleElements"]
        .as_array()
        .expect("elements")
        .iter()
        .map(|e| &e["id"])
        .collect();
    assert!(ids.contains(&&value!("email")), "{failure}");
}

#[test]
fn a_filled_line_says_no_piece_of_the_secret_the_selector_holds() {
    let mut walked = 0;
    for (selector, said) in [
        ("id:nter2-mark", "filled id:*** (14 chars)"),
        ("id:email", "filled id:email (14 chars)"),
    ] {
        let (_, named) = selector.split_once(':').expect("a kind");
        let typed = (SECRET, true);
        let out = fill(selector, named, landed(named), typed, false, &[]);
        let shown = text(&out);
        assert_eq!(out.status.code(), Some(0), "{shown}");
        assert!(shown.contains(said), "{shown}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_flow_s_warning_of_a_missed_tap_says_the_secret_in_no_name() {
    let mut walked = 0;
    for said in SAID {
        let host = Host::new("missed-fill-run");
        let mut run = flow(
            &host,
            said,
            &forced("other"),
            "--json",
            &["--force-key-events"],
        );
        let out = run
            .env("SMIX_TAP_HIT_MISMATCH", "warn")
            .output()
            .expect("smix runs");
        let shown = text(&out);
        assert!(out.status.success(), "{shown}");
        no_secret(&shown, said);
        assert!(shown.contains(MISSED), "{shown}");
        assert!(shown.contains(r#"inside id="***""#), "{shown}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

#[test]
fn a_tap_of_its_own_is_warned_of_once_with_every_name() {
    let paths = [
        ("/tree", field(value!({ "identifier": SECRET }))),
        ("/tap-at-norm-coord", landed("other")),
    ];
    let mut walked = 0;
    for verb in ["tap", "long-press"] {
        let (port, _) = runner(&paths, Answer::new("404 Not Found", ""));
        let m = machine("missed-tap");
        let port = port.to_string();
        let target = format!("id:{SECRET}");
        let line = [verb, &target, "--platform", "ios", "--runner-port", &port];
        let out = smix(&m, &line)
            .env_remove("SMIX_DEVICE")
            .env("SMIX_TAP_HIT_MISMATCH", "warn")
            .output()
            .expect("smix runs");
        std::fs::remove_dir_all(&m).expect("the test's own machine directory");
        let warned = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(
            warned.matches("smix: warning: tap did not land").count(),
            1,
            "{warned}"
        );
        let names = format!("id=\"{SECRET}\" but the tapped point is inside id=\"other\"");
        assert!(warned.contains(&names), "{warned}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}
