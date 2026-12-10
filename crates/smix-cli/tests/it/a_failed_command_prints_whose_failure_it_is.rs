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
    // an owner in the environment of the machine running the tests is not this test's
    let run = |line: &[&str]| {
        host.command(line)
            .env_remove("SMIX_OWNER")
            .output()
            .expect("smix runs")
    };
    let plain = run(&case.line);
    if plain.status.code() != Some(case.exit) {
        wrong.push(format!(
            "without --json it exits {:?}, not {}: {}",
            plain.status.code(),
            case.exit,
            text(&plain)
        ));
    }
    let out = run(&[&case.line[..], &["--json"]].concat());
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
    assert_eq!(cases.len(), 16);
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
    assert_eq!(cases.len(), 18);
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

/// A command that says its failure on stderr and ends by an exit code of
/// its own choosing, with no error value behind it.
#[test]
fn a_command_that_ends_by_an_exit_code_of_its_own() {
    const DEVICE: &str = "emulator-5998";
    let host = a_host("whose-failure-code");
    for line in [
        &["lease", "scope", "s", "--device", DEVICE][..],
        &["lease", "acquire", "--scope", "s", "--holder", "a"],
    ] {
        let o = host.run(line);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    }
    let case = |line: Vec<&'static str>, exit, cause, verb: &str| Case {
        line,
        exit,
        cause,
        code: "DRIVER_ERROR",
        verb: verb.into(),
    };
    let cases = [
        case(vec!["migrate", "--in-place"], 2, "flow", "migrate"),
        case(vec!["cleanup"], 2, "flow", "cleanup"),
        // a scope another holder has
        case(
            vec!["lease", "acquire", "--scope", "s", "--holder", "b"],
            7,
            "host",
            "lease acquire",
        ),
        case(
            vec!["lease", "scope", "s", "--remove"],
            7,
            "host",
            "lease scope",
        ),
        // renewing what the caller does not hold
        case(
            vec!["lease", "renew", "--scope", "s", "--holder", "b"],
            1,
            "flow",
            "lease renew",
        ),
        // a device command on a device in that scope
        case(
            vec!["sim", "frontmost", "--device", DEVICE],
            7,
            "host",
            "sim frontmost",
        ),
        // a flag `--host` cannot carry over
        case(
            vec!["--host", "made-up-host", "run", "f.yaml", "--nodes", "n"],
            2,
            "flow",
            "run",
        ),
    ];
    assert_eq!(cases.len(), 7);
    drive(&host, "code", &cases);

    // refused only with `--json`, which wants stdout for itself
    let line = ["sim", "screenshot", "--device", SIM, "-", "--json"];
    let out = host.run(&line);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let said = object(&out, "screenshot");
    assert_eq!(said["ok"], false);
    assert_eq!(said["verb"], "sim screenshot");
    assert_eq!(said["cause"], "flow");
    assert_eq!(said["code"], "DRIVER_ERROR");
    assert!(said["message"].as_str().unwrap().contains("name a file"));
}

/// A value the caller gave is the caller's, wherever the command reads it.
#[test]
fn a_value_the_caller_gave_wrong_is_the_flow_s() {
    let host = a_host("whose-failure-value");
    let cases = [Case {
        // neither `--text` nor `--text-env`
        line: vec!["fill", "--id", "a", "--device", SIM],
        exit: 1,
        cause: "flow",
        code: "DRIVER_ERROR",
        verb: "fill".into(),
    }];
    drive(&host, "value", &cases);
    // a runner port in the environment that is not a port
    let out = host
        .command(&["tap", "--id", "a", "--device", SIM, "--json"])
        .env("SMIX_RUNNER_PORT", "not-a-port")
        .output()
        .expect("smix runs");
    let said = object(&out, "tap");
    assert_eq!(said["cause"], "flow", "{said}");
    assert_eq!(said["verb"], "tap", "{said}");
    assert!(
        said["message"].as_str().unwrap().contains("not-a-port"),
        "{said}"
    );
}
