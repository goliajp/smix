//! A command that fails says whose failure it is, and its exit code says
//! which kind of failure, whichever command it was.
//!
//! `sim push` exited 4, 5 and 6 for an app that is not installed, one that
//! may not show notifications and a payload the platform does not take:
//! the same numbers `smix run` gives an invalid flow file and a runner
//! that did not answer. And `tap` with no runner up exited 1, the code of
//! a tap the app refused, where `smix run` on the same port exited 6. Here
//! every command that needs a runner is sent to a port nothing listens on,
//! and `sim push` to a stand-in `simctl` that refuses each way.

use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_refused_prints_the_failure_shape::{FAILURE_KEYS, dispatched_by, line_for};
use super::every_command_answers_in_json::EMULATOR;
use std::path::Path;
use std::process::Output;

/// The command ran and did not do what was asked.
const FAILED: i32 = 1;
/// The flow file is not one smix can run.
const FLOW_INVALID: i32 = 4;
/// No runner answered on the port the command resolved.
const NO_RUNNER: i32 = 6;

/// The failure `out` printed, held to the shape every failure has.
fn failure(out: &Output, what: &str, verb: &str) -> serde_json::Value {
    let said = object(out, what);
    assert_eq!(said["ok"], false, "`{what}`: {said}");
    assert_eq!(said["verb"], verb, "`{what}`: {said}");
    for key in FAILURE_KEYS {
        assert!(
            said.get(key).is_some(),
            "`{what}` failed and its object has no `{key}`: {said}"
        );
    }
    for words in ["cause", "code", "message"] {
        assert!(
            said[words].as_str().is_some_and(|w| !w.is_empty()),
            "`{what}` failed and its `{words}` says nothing: {said}"
        );
    }
    assert!(said["suggestions"].is_array(), "`{what}`: {said}");
    said
}

/// The command line of a command that reads the screen through its runner.
fn reading(dispatched: &str) -> &'static [&'static str] {
    match dispatched {
        "find" => &["find", "id:row", "--platform", "ios"],
        "wait_for" => &[
            "wait-for",
            "id:row",
            "--timeout-ms",
            "300",
            "--platform",
            "android",
        ],
        "tree" => &["tree", "--platform", "ios"],
        "describe" => &["describe"],
        "system_popups" => &["system-popups"],
        "system_popup_action" => &["system-popup-action", "popup-1", "button-1"],
        other => panic!(
            "`{other}` is dispatched with the commands that read the screen and this test \
             has no command line for it: give it one, so it is held to the code too"
        ),
    }
}

/// The command line of every command that sends its first request to its
/// runner without asking `/health` before: the commands `src/cmd/act.rs`
/// and `src/cmd/screen.rs` dispatch.
pub(super) fn lines_that_ask_a_runner() -> Vec<&'static [&'static str]> {
    let mut lines: Vec<&[&str]> = Vec::new();
    for name in dispatched_by("act") {
        lines.push(line_for(&name).unwrap_or_else(|| reading(&name)));
    }
    for name in dispatched_by("screen") {
        lines.push(reading(&name));
    }
    lines
}

/// Every such command, sent to the port `at` gives, exits 6 with the one
/// failure of a runner that never answered. Returns how many were sent.
pub(super) fn each_is_exit_6_at<P: AsRef<std::ffi::OsStr>>(m: &Path, at: impl Fn() -> P) -> usize {
    let mut walked = 0;
    for args in lines_that_ask_a_runner() {
        let port = at();
        let port = port.as_ref().to_str().expect("a port is digits");
        let mut line = args.to_vec();
        line.extend(["--runner-port", port, "--json"]);
        let out = smix(m, &line)
            .env_remove("SMIX_RUNNER_PORT")
            .env_remove("SMIX_DEVICE")
            .output()
            .expect("smix runs");
        let what = format!("smix {}", line.join(" "));
        assert_eq!(
            out.status.code(),
            Some(NO_RUNNER),
            "`{what}` had no runner to ask and did not exit {NO_RUNNER}: {}",
            text(&out)
        );
        let said = failure(&out, &what, args[0]);
        // nothing listens on a port of the machine smix runs on: nothing
        // was read from the device, or from the app
        assert_eq!(said["cause"], "host", "`{what}`: {said}");
        assert_eq!(said["code"], "DRIVER_ERROR", "`{what}`: {said}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(smix_runner_client::NEVER_ANSWERED),
            "`{what}`: {}",
            text(&out)
        );
        walked += 1;
    }
    walked
}

#[test]
fn no_runner_answering_is_one_code_and_one_cause_from_every_command_that_needs_one() {
    let m = machine("no-runner");
    let walked = each_is_exit_6_at(&m, super::nobody_listens::nobody_listens);
    assert_eq!(walked, 18);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A runner that answers and refuses is not a runner that did not answer.
#[test]
fn a_runner_that_answered_with_a_refusal_is_a_failure_and_not_a_missing_runner() {
    use super::plain_runner::{Answer, runner};
    let m = machine("runner-refused");
    let (port, _asked) = runner(
        &[],
        Answer::new(
            "200 OK",
            r#"{"ok":false,"error":"refused_by_the_stand_in"}"#.to_string(),
        ),
    );
    let port = port.to_string();
    let out = smix(
        &m,
        &[
            "hide-keyboard",
            "--platform",
            "ios",
            "--runner-port",
            &port,
            "--json",
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(FAILED), "{}", text(&out));
    failure(&out, "smix hide-keyboard", "hide-keyboard");
    std::fs::remove_dir_all(&m).unwrap();
}

fn push(host: &Host, payload: &serde_json::Value) -> Output {
    let file = host.at("payload.json");
    std::fs::write(&file, payload.to_string()).expect("the temp dir is writable");
    host.run(&[
        "sim",
        "push",
        "--device",
        SIMULATOR,
        "--app",
        APP,
        "--payload",
        &file,
        "--json",
    ])
}

#[test]
fn each_refusal_of_a_push_is_a_failure_that_says_whose_it_is() {
    let aps = serde_json::json!({ "aps": { "alert": "It is on its way" } });
    // the stand-in simctl, the payload, whose failure, its code, its words
    let refusals = [
        (
            "simctl\\ get_app_container*) echo 'No such file or directory' >&2; exit 2;;",
            aps.clone(),
            "app",
            "APP_NOT_RUNNING",
            "is not installed",
        ),
        (
            "simctl\\ get_app_container*) echo '/made-up/App.app'; exit 0;;\n\
             simctl\\ push*) echo 'Source is not authorized' >&2; exit 1;;",
            aps,
            "device",
            "DRIVER_ERROR",
            "may not show notifications",
        ),
        (
            "simctl\\ get_app_container*) echo '/made-up/App.app'; exit 0;;",
            serde_json::json!({ "order": 7 }),
            "flow",
            "DRIVER_ERROR",
            "no `aps` object",
        ),
    ];
    let mut refused = 0;
    for (arms, payload, cause, code, words) in refusals {
        let host = Host::new("push-refused");
        host.xcrun(&format!("{arms}\n{}", simulator(&host)));
        let out = push(&host, &payload);
        let what = format!("sim push refused with `{words}`");
        assert_eq!(
            out.status.code(),
            Some(FAILED),
            "{what}: a refused push is a failure, and why is in `cause` and `code`: {}",
            text(&out)
        );
        let said = failure(&out, &what, "sim push");
        assert_eq!(said["cause"], cause, "{what}: {said}");
        assert_eq!(said["code"], code, "{what}: {said}");
        assert!(
            said["message"].as_str().is_some_and(|m| m.contains(words)),
            "{what}: {said}"
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(words),
            "{what}: {}",
            text(&out)
        );
        refused += 1;
    }
    assert_eq!(refused, 3);

    // a payload file that is not there is the machine's, not the payload's
    let host = Host::new("push-unread");
    host.xcrun(&simulator(&host));
    let missing = host.at("not-there.json");
    let out = host.run(&[
        "sim",
        "push",
        "--device",
        SIMULATOR,
        "--app",
        APP,
        "--payload",
        &missing,
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(FAILED), "{}", text(&out));
    let said = failure(&out, "sim push of a file that is not there", "sim push");
    assert_eq!(said["cause"], "host", "{said}");
}

#[test]
fn the_push_command_keeps_no_exit_code_of_its_own() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/push_cmd.rs");
    let text = std::fs::read_to_string(&source)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", source.display()));
    let prod = text.split("#[cfg(test)]").next().expect("a first part");
    assert!(
        prod.contains("PushRefused::NotInstalled"),
        "the refusals are no longer judged in {}",
        source.display()
    );
    let own: Vec<&str> = prod
        .lines()
        .filter(|l| {
            [" => 4", " => 5", " => 6", "from(4)", "from(5)", "from(6)"]
                .iter()
                .any(|site| l.contains(site))
                || l.trim().starts_with("fn code(")
        })
        .collect();
    assert!(own.is_empty(), "{own:?}");
}

fn run_flow(m: &Path, dir: &Path, flow: &str) -> Output {
    let port = super::nobody_listens::nobody_listens();
    smix(
        m,
        &[
            "run",
            "--platform",
            "android",
            "--runner-port",
            &port,
            "--json",
            flow,
        ],
    )
    .current_dir(dir)
    .env_remove("SMIX_DEVICE")
    .env_remove("SMIX_RUNNER_PORT")
    .output()
    .unwrap()
}

#[test]
fn a_flow_that_runs_itself_is_invalid_and_a_file_that_cannot_be_read_is_the_machine_s() {
    let m = machine("whose-flow");
    let dir = machine("whose-flow-files");
    for (name, next) in [("a.yaml", "b.yaml"), ("b.yaml", "a.yaml")] {
        let body = format!("appId: jp.example.app\n---\n- runFlow: {next}\n");
        std::fs::write(dir.join(name), body).unwrap();
    }
    let o = run_flow(&m, &dir, "a.yaml");
    assert_eq!(o.status.code(), Some(FLOW_INVALID), "{}", text(&o));
    assert!(text(&o).contains("cycle"), "{}", text(&o));

    let o = run_flow(&m, &dir, "not-there.yaml");
    assert_eq!(o.status.code(), Some(FAILED), "{}", text(&o));
    let said = object(&o, "smix run not-there.yaml --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    for d in [&m, &dir] {
        std::fs::remove_dir_all(d).unwrap();
    }
}

/// How a source file asks for the port its command's runner is on.
const RESOLVES: [&str; 3] = [
    "runner_dial_port(",
    "runner_dial_target(",
    "act::runner_port(",
];

/// The source files that resolve a runner port, by how often they do.
pub(super) fn files_that_resolve_a_runner_port() -> Vec<(String, usize)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for (path, body) in super::source_tree::files(&root, "rs") {
        let file = path.strip_prefix(&root).unwrap().display().to_string();
        // where the three are declared, and tested
        if file == "runner_target.rs" {
            continue;
        }
        // an inline test module ends the file; a test-only `mod x;` does not
        let prod = body
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .expect("a first part");
        let sites = prod
            .lines()
            .filter(|l| RESOLVES.iter().any(|call| l.contains(call)))
            .count();
        if sites > 0 {
            found.push((file, sites));
        }
    }
    found.sort();
    found
}

/// The arms of an emulator with one notification posted, its shade open.
pub(super) fn emulator_with_a_notification(host: &Host) -> String {
    let posted = host.at("posted.txt");
    std::fs::write(
        &posted,
        format!(
            "  Notification List:\n    NotificationRecord(0x01: pkg={APP} user=UserHandle{{0}} id=7)\n      \
             flags=AUTO_CANCEL\n      key=0|{APP}|7|null|10500\n      notification=\n            \
             extras={{\n                android.title=String (Order)\n                \
             android.text=String (It is on its way)\n            }}\n      \
             mCreationTimeMs=1795471390164\n"
        ),
    )
    .expect("the temp dir is writable");
    format!(
        "{}\n\
         *dumpsys\\ notification*) cat '{posted}'; exit 0;;\n\
         *dumpsys\\ window*) echo '  mCurrentFocus=Window{{1a2b3c u0 NotificationShade}}'; \
         echo '  isKeyguardShowing=false'; exit 0;;\n\
         *dumpsys\\ power*) echo '  mWakefulness=Awake'; exit 0;;\n\
         *wm\\ size*) echo 'Physical size: 1080x2400'; exit 0;;",
        listed()
    )
}

/// What a walk over the files that resolve a runner port met.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Walked {
    /// Command lines sent, each seen to exit 6 as the host's failure.
    pub(super) sent: usize,
    /// Of those, the ones whose first request is not `/health`.
    pub(super) not_asking_health_first: usize,
    /// Files whose commands are walked by name elsewhere.
    pub(super) by_name: usize,
    /// Files whose commands ask the runner for nothing.
    pub(super) asks_nothing: usize,
}

/// Whether the commands of `file` ask `/health` before anything else:
/// only the flow runner does, through the SDK's connect, and a file hands
/// its port to it by naming its crate.
fn asks_health_first(file: &str) -> bool {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    let body = std::fs::read_to_string(&path).expect("a source file reads");
    body.contains("smix_adapter_maestro")
}

/// Every file that resolves a runner port, and whether its commands then
/// ask that runner for something. The ones that do are run with no runner;
/// a file this does not name fails the test until it is placed.
#[test]
fn every_other_command_that_asks_a_runner_exits_with_the_same_code() {
    let walked = each_other_command_is_exit_6_at(
        "no-runner-others",
        super::nobody_listens::nobody_listens,
    );
    assert_eq!(
        walked,
        Walked {
            sent: 9,
            not_asking_health_first: 8,
            by_name: 2,
            asks_nothing: 5,
        }
    );
}

/// Each such command, sent to the port `at` gives, exits 6 as the host's
/// failure.
pub(super) fn each_other_command_is_exit_6_at<P: AsRef<std::ffi::OsStr>>(
    name: &str,
    at: impl Fn() -> P,
) -> Walked {
    let host = Host::new(name);
    host.adb(&emulator_with_a_notification(&host));
    let out = host.at("out.json");
    let baseline = host.at("baseline.json");
    let root = serde_json::json!({
        "rawType": "application", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0}, "children": []
    });
    std::fs::write(&baseline, root.to_string()).unwrap();
    let flow = host.at("ok.yaml");
    std::fs::write(&flow, "appId: jp.example.app\n---\n- tapOn: go\n").unwrap();

    let ios = Host::new(&format!("{name}-simulator"));
    ios.xcrun(&simulator(&ios));
    let shot = host.at("shot.png");
    // a made-up phone: the stand-in devicectl offers it nothing
    let phone = [
        "sim",
        "register",
        "phone",
        "--device",
        "00000000-0000000000000C13",
        "--kind",
        "physical-ios",
    ];
    let registered = host.run(&phone);
    assert_eq!(registered.status.code(), Some(0), "{}", text(&registered));

    let mut walked = Walked {
        sent: 0,
        not_asking_health_first: 0,
        by_name: 0,
        asks_nothing: 0,
    };
    for (file, sites) in files_that_resolve_a_runner_port() {
        let lines: Vec<Vec<&str>> = match file.as_str() {
            // walked by name, and held to the whole failure, above
            "cmd/act.rs" | "cmd/screen.rs" => {
                walked.by_name += 1;
                continue;
            }
            // these start, stop or look for a runner and ask it for nothing
            // the command is for: `doctor` reports a runner that is not up
            // as a finding, `diagnostic dump` prints what this side holds
            // and warns, `down`, `capsule` and `runner cycle` / `supervise`
            // end or start one
            "main.rs" | "cmd/diagnostic.rs" | "cmd/machine.rs" | "cmd/capsule.rs"
            | "cmd/runner.rs" => {
                walked.asks_nothing += 1;
                continue;
            }
            // a phone devicectl cannot capture is seen through its runner
            "cmd/sim_io.rs" => vec![vec!["sim", "screenshot", "--device", "phone", &shot]],
            "cmd/authoring.rs" => vec![
                vec!["authoring", "suggest", "Sign In"],
                vec!["authoring", "capture-tree", &out],
                vec!["authoring", "capture-taps", "--output", &out],
                vec!["authoring", "diff-tree", &baseline],
                vec!["authoring", "sample-tree", &out, "--duration-ms", "300"],
            ],
            // a simulator: an emulator is laid through its console first
            "orientation_cmd.rs" => vec![vec![
                "sim",
                "orientation",
                "landscape",
                "--device",
                SIMULATOR,
            ]],
            "notification_cmd.rs" => vec![vec![
                "sim",
                "notification",
                "tap",
                "--device",
                EMULATOR,
                "--app",
                APP,
                "--title",
                "Order",
            ]],
            "cmd/run/batch.rs" => vec![vec!["run", "--platform", "android", &flow]],
            other => panic!(
                "{other} resolves a runner port and this test does not say whether its \
                 commands ask that runner for anything: give it a command line, so it is \
                 held to the code too"
            ),
        };
        // a way to a runner's port with no command line here
        assert_eq!(lines.len(), sites, "{file}: {lines:?}");
        let health_first = asks_health_first(&file);
        for args in lines {
            let port = at();
            let port = port.as_ref().to_str().expect("a port is digits");
            let mut line = args.clone();
            line.extend(["--runner-port", port, "--json"]);
            let on = if file == "orientation_cmd.rs" {
                &ios
            } else {
                &host
            };
            let o = on
                .command(&line)
                .env_remove("SMIX_RUNNER_PORT")
                .output()
                .expect("smix runs");
            assert_eq!(o.status.code(), Some(NO_RUNNER), "{line:?}: {}", text(&o));
            // the object says whose failure it is, the same from each of them
            let stdout = String::from_utf8_lossy(&o.stdout);
            let said: serde_json::Value = serde_json::from_str(stdout.trim())
                .unwrap_or_else(|e| panic!("{line:?} printed no one object ({e}): {}", text(&o)));
            assert_eq!(said["ok"], false, "{line:?}: {said}");
            assert_eq!(said["cause"], "host", "{line:?}: {said}");
            walked.sent += 1;
            walked.not_asking_health_first += usize::from(!health_first);
        }
    }
    walked
}
