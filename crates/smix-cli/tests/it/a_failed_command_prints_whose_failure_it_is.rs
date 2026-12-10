//! A command that fails under `--json` prints the failure shape whatever
//! command it is: whose failure it is, its code and its message, beside
//! the keys every failure has.
//!
//! Only the act and screen commands and `run` did. `smix sim terminate
//! --device <no such device> --json` printed `{"ok": false, "verb": "sim
//! terminate"}`, a value typed for another kind of device printed four
//! keys, and a command line clap refused printed nothing on stdout.
//!
//! Each family of failures is driven here through every exit a host with
//! no device can reach, and counted.

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::simulator;
use super::a_value_typed_for_another_kind_of_device_is_a_usage_error::{a_host, lines};

const SIM: &str = "made-up-sim";

/// One failing command line and what its failure is judged to be.
struct Case {
    line: Vec<&'static str>,
    exit: i32,
    cause: &'static str,
    code: &'static str,
    verb: String,
}

/// What is wrong with what `case` printed; nothing when it is the failure
/// shape with the judged values.
fn wrong(host: &Host, case: &Case) -> Vec<String> {
    let mut wrong = Vec::new();
    let plain = host.run(&case.line);
    if plain.status.code() != Some(case.exit) {
        wrong.push(format!(
            "without --json it exits {:?}, not {}: {}",
            plain.status.code(),
            case.exit,
            text(&plain)
        ));
    }
    let out = host.run(&[&case.line[..], &["--json"]].concat());
    if out.status.code() != Some(case.exit) {
        wrong.push(format!("exits {:?}, not {}", out.status.code(), case.exit));
    }
    if out.stdout.is_empty() {
        wrong.push(format!("printed no object: {}", text(&out)));
        return wrong;
    }
    let said = object(&out, &case.line.join(" "));
    let causes: Vec<&str> = smix_error::Cause::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(causes.len(), 7);
    if said["ok"] != false {
        wrong.push(format!("ok is {}", said["ok"]));
    }
    if said["verb"] != case.verb.as_str() {
        wrong.push(format!("verb is {}, not {}", said["verb"], case.verb));
    }
    match said["cause"].as_str() {
        None => wrong.push(format!("object has no `cause`: {said}")),
        Some(cause) if !causes.contains(&cause) => {
            wrong.push(format!("cause {cause} is none of the seven"));
        }
        Some(cause) if cause != case.cause => {
            wrong.push(format!("cause is {cause}, judged {}: {said}", case.cause));
        }
        Some(_) => {}
    }
    if said["code"] != case.code {
        wrong.push(format!("code is {}, not {}", said["code"], case.code));
    }
    if said["message"].as_str().is_none_or(str::is_empty) {
        wrong.push(format!("message is {}", said["message"]));
    }
    let keys = said.as_object().expect("an object");
    for key in ["device", "visibleElements", "suggestions"] {
        if !keys.contains_key(key) {
            wrong.push(format!("no `{key}` key"));
        }
    }
    wrong
}

/// Drive every case and say all that is wrong at once.
fn drive(host: &Host, family: &str, cases: &[Case]) {
    let wrong: Vec<String> = cases
        .iter()
        .flat_map(|case| {
            wrong(host, case)
                .into_iter()
                .map(|w| format!("{family}: `{}`: {w}", case.line.join(" ")))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Failures whose type already says what happened: a value typed for
/// another kind of device, a device nobody registered, a host tool that
/// exited non-zero.
#[test]
fn a_failure_its_type_names() {
    let host = a_host("whose-failure-typed");
    host.xcrun(&format!(
        "simctl\\ terminate*) echo 'stand-in refuses' >&2; exit 3;;\n{}",
        simulator(&host)
    ));
    let mut cases: Vec<Case> = lines()
        .into_iter()
        .map(|(_, line, _)| Case {
            verb: line[..2].join(" "),
            line,
            exit: 2,
            cause: "flow",
            code: "DRIVER_ERROR",
        })
        .collect();
    assert_eq!(cases.len(), 15);
    cases.push(Case {
        line: vec![
            "sim",
            "terminate",
            "--device",
            "made-up-nobody",
            "--app",
            "a.b",
        ],
        exit: 1,
        cause: "flow",
        code: "DRIVER_ERROR",
        verb: "sim terminate".into(),
    });
    cases.push(Case {
        line: vec!["sim", "terminate", "--device", SIM, "--app", "a.b"],
        exit: 1,
        cause: "unknown",
        code: "DRIVER_ERROR",
        verb: "sim terminate".into(),
    });
    assert_eq!(cases.len(), 17);
    drive(&host, "typed", &cases);
}

/// A command line refused before any command ran.
#[test]
fn a_command_line_refused_before_anything_ran() {
    let host = a_host("whose-failure-usage");
    let usage = |line: Vec<&'static str>, verb: &str| Case {
        line,
        exit: 2,
        cause: "flow",
        code: "DRIVER_ERROR",
        verb: verb.into(),
    };
    let cases = [
        // a flag the command does not have
        usage(
            vec!["sim", "boot", "--device", SIM, "--no-such-flag"],
            "sim boot",
        ),
        // a value the command needs
        usage(vec!["sim", "terminate"], "sim terminate"),
        // `fill`, whose values are masked in what clap says
        usage(vec!["fill"], "fill"),
        // a selector named twice
        usage(
            vec!["tap", "--id", "a", "--label", "b", "--device", SIM],
            "tap",
        ),
        // a command 26 had
        usage(vec!["runner", "list"], "runner"),
        // an owner that is not a name
        usage(vec!["--owner", "two words", "status"], "status"),
    ];
    assert_eq!(cases.len(), 6);
    drive(&host, "usage", &cases);
}

/// A failure the command has only a sentence for: nothing at the place
/// says whose it is, and the object says exactly that.
#[test]
fn a_failure_with_only_a_sentence_is_unknown_and_says_what_is_missing() {
    let host = a_host("whose-failure-sentence");
    host.xcrun(&simulator(&host));
    let line = [
        "sim",
        "permission",
        "--device",
        SIM,
        "--app",
        "a.b",
        "no-such-permission",
        "grant",
    ];
    let cases = [Case {
        line: line.to_vec(),
        exit: 1,
        cause: "unknown",
        code: "DRIVER_ERROR",
        verb: "sim permission".into(),
    }];
    drive(&host, "sentence", &cases);
    let said = object(&host.run(&[&line[..], &["--json"]].concat()), "permission");
    let message = said["message"].as_str().expect("a message");
    assert!(
        message.ends_with("(this command does not yet say whose failure this is)"),
        "{message}"
    );
    assert!(message.contains("no-such-permission"), "{message}");
}
