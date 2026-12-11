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

use super::a_device_change_is_read_back::{Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::simulator;
use super::a_value_typed_for_another_kind_of_device_is_a_usage_error::{a_host, lines};
use super::every_command_answers_in_json::EMULATOR;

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
    // the message is what stderr says after `error: `, clap's refusals too
    let mut read = 0;
    for case in &cases {
        let out = host.run(&[&case.line[..], &["--json"]].concat());
        let said = object(&out, "usage");
        let message = said["message"].as_str().expect("a message");
        assert!(!message.starts_with("error:"), "{:?}: {message}", case.line);
        let first = message.lines().next().expect("a first line");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(&format!("error: {first}")),
            "{:?}: the message is not the sentence on stderr: {message:?} / {stderr}",
            case.line
        );
        read += 1;
    }
    assert_eq!(read, 6);
}

/// A failure the command has only a sentence for: nothing at the place
/// says whose it is, and the object says exactly that.
#[test]
fn a_failure_with_only_a_sentence_is_unknown_in_its_own_words() {
    let host = a_host("whose-failure-sentence");
    host.xcrun(&simulator(&host));
    // adb lists the emulator and refuses every shell command, in words
    // with no typed reason beside them
    host.adb(&format!(
        "{}\n*shell*) echo 'stand-in refuses' >&2; exit 1;;",
        listed()
    ));
    let line = ["sim", "settings", "--device", EMULATOR];
    let cases = [Case {
        line: line.to_vec(),
        exit: 1,
        cause: "unknown",
        code: "DRIVER_ERROR",
        verb: "sim settings".into(),
    }];
    drive(&host, "sentence", &cases);
    let said = object(&host.run(&[&line[..], &["--json"]].concat()), "settings");
    let message = said["message"].as_str().expect("a message");
    // the error's own words and nothing after them: a script matches on it
    let stderr = text(&host.run(&line));
    assert!(
        stderr.contains(&format!("error: {message}")),
        "the message is not the sentence on stderr: {message:?} / {stderr}"
    );
    assert!(message.contains("stand-in refuses"), "{message}");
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

/// A one-pixel image.
#[rustfmt::skip]
const PNG: [u8; 69] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
    0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
    0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f,
    0x00, 0x05, 0xfe, 0x02, 0xfe, 0x0d, 0xef, 0x46, 0xb8, 0x00, 0x00, 0x00,
    0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// `annotate` reads a file, draws on it and writes a file: a file that
/// cannot be read or written is the host's, a file that is no image and
/// words that are no annotation are the caller's.
#[test]
fn annotate_says_whether_the_file_or_the_words_were_wrong() {
    let host = a_host("whose-failure-annotate");
    std::fs::write(host.at("ok.png"), PNG).unwrap();
    std::fs::write(host.at("words.png"), "not an image").unwrap();
    let case = |line: Vec<&'static str>, cause| Case {
        line,
        exit: 1,
        cause,
        code: "DRIVER_ERROR",
        verb: "annotate".into(),
    };
    let cases = [
        case(vec!["annotate", "missing.png", "out.png"], "host"),
        case(vec!["annotate", "words.png", "out.png"], "flow"),
        case(
            vec!["annotate", "ok.png", "out.png", "--font", "missing.ttf"],
            "host",
        ),
        case(
            vec!["annotate", "ok.png", "out.png", "--annotate", "scribble"],
            "flow",
        ),
        case(
            vec!["annotate", "ok.png", "out.png", "--compression", "loud"],
            "flow",
        ),
        case(vec!["annotate", "ok.png", "no-such-dir/out.png"], "host"),
    ];
    assert_eq!(cases.len(), 6);
    drive(&host, "annotate", &cases);
    // the image is one the command takes: with nothing wrong it is written
    let fine = host.run(&["annotate", "ok.png", "out.png"]);
    assert_eq!(fine.status.code(), Some(0), "{}", text(&fine));
}
