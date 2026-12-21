//! A read-back whose answer the device can undo afterwards either reads
//! until the state has stayed or says `readOnce: true` beside a
//! `verified: true`, as one table in the code says per platform. The CLI
//! guide's table is held to that table, and each place it lists is run to
//! `verified: true` against stand-ins to see the flag where the table puts
//! it and nowhere else.

use super::a_device_change_is_read_back::{APP, Host, USERS, done, listed};
use super::a_device_setting_is_read_back::result_with;
use super::a_failure_says_whose_it_is::emulator_with_a_notification;
use super::a_json_answer_is_one_object::object;
use super::a_later_look_reads_what_a_command_set::{changed, emulator_settings, recorded};
use super::a_read_back_looks_until_the_bound::popups;
use super::a_recorded_runner_that_does_not_answer_is_said::recorded_on;
use super::a_scope_is_taken_in_turn::machine;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::an_act_is_read_back::{json, ok, result_of, window};
use super::every_command_answers_in_json::EMULATOR;
use super::plain_runner::{Answer, runner};
use serde_json::Value;
use smix_sdk::looked::{Platform, ReadOnceAt};

/// The rows of the CLI guide's table of read-backs that can be undone,
/// each split into its cells.
fn rows() -> Vec<Vec<String>> {
    let guide =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ai-guide/05-cli.md");
    let text = std::fs::read_to_string(guide).expect("the CLI guide is there");
    let mut lines = text
        .lines()
        .skip_while(|l| !l.starts_with("| Read-back | iOS | Android |"));
    assert!(
        lines.next().is_some(),
        "the guide has no table of read-backs"
    );
    lines
        .skip(1)
        .take_while(|l| l.starts_with('|'))
        .map(|l| {
            let cells = l.trim_matches('|').split(" | ");
            cells.map(|c| c.trim().to_string()).collect()
        })
        .collect()
}

/// How the guide writes the rule of `at` on `on`.
fn cell(at: ReadOnceAt, on: Platform) -> &'static str {
    at.rule(on).map_or("—", |rule| rule.word())
}

#[test]
fn the_guide_has_one_row_for_every_read_saying_how_it_answers_on_each_platform() {
    let rows = rows();
    assert_eq!(rows.len(), 10, "{rows:?}");
    for at in ReadOnceAt::ALL {
        let name = format!("`{}`", at.command());
        let row: Vec<_> = rows.iter().filter(|r| r[0] == name).collect();
        assert_eq!(row.len(), 1, "{name}: {rows:?}");
        let row = row[0];
        assert_eq!(row.len(), 5, "{name}: {row:?}");
        assert_eq!(row[1], cell(at, Platform::Ios), "{name} on iOS");
        assert_eq!(row[2], cell(at, Platform::Android), "{name} on Android");
        assert!(!row[3].is_empty() && !row[4].is_empty(), "{name}: {row:?}");
    }
    assert_eq!(ReadOnceAt::ALL.len(), 10);
}

/// `smix <args> --runner-port <port> --json` against an emulator whose
/// runner, recorded on that port, answers `paths`: what it printed.
fn act_on_emulator(tag: &str, paths: &[(&str, Answer)], args: &[&str]) -> Value {
    let host = Host::new(tag);
    host.adb(&listed());
    let (port, _) = runner(paths, ok());
    recorded_on(&host, EMULATOR, "androidRunner", port);
    let port = port.to_string();
    let mut line = args.to_vec();
    line.extend(["--runner-port", &port, "--json"]);
    let out = host.command(&line).output().expect("smix runs");
    object(&out, &format!("smix {}", line.join(" ")))
}

fn hide_keyboard() -> Vec<(Value, Platform)> {
    let empty = serde_json::json!({
        "rawType": "hierarchy", "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": {"x": 0, "y": 0, "w": 1080, "h": 2340}, "children": []
    });
    let paths = [("/tree", Answer::new("200 OK", empty.to_string()))];
    let args = ["hide-keyboard", "--platform", "android"];
    vec![(
        act_on_emulator("once-hide", &paths, &args),
        Platform::Android,
    )]
}

fn window_size() -> Vec<(Value, Platform)> {
    let paths = [("/window-size", window(true, 1024, 768))];
    let args = ["window-size", "1024x768", "--platform", "android"];
    vec![(
        act_on_emulator("once-window", &paths, &args),
        Platform::Android,
    )]
}

fn launch_with_a_runner() -> Vec<(Value, Platform)> {
    let host = Host::new("once-launch");
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'Activity: {APP}/.Main'; echo 'Complete'; exit 0;;\n\
         *dumpsys\\ activity*) echo '    ResumedActivity: ActivityRecord{{27c u0 {APP}/.Main t12}}'; \
         exit 0;;\n{USERS}\n{}",
        emulator_with_a_notification(&host)
    ));
    let windows = format!(
        r#"{{"ok":true,"windows":[{{"package":"{APP}","type":1,"rootReadable":true,"focused":true}}]}}"#
    );
    let (port, _) = runner(&[("/windows", Answer::new("200 OK", windows))], ok());
    recorded_on(&host, EMULATOR, "androidRunner", port);
    let said = done(
        &host,
        &["sim", "launch", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(
        said["after"]["readThrough"],
        serde_json::json!(["adb dumpsys activity", "the runner's window list"]),
        "{said}"
    );
    vec![(said, Platform::Android)]
}

/// A popup on an emulator read gone at every look after the press.
fn popup_action() -> Vec<(Value, Platform)> {
    let camera = [("popup-1", "Allow camera?")];
    let paths = [
        ("/system-popups", popups(&camera)),
        ("/system-popups", popups(&[])),
    ];
    let args = ["system-popup-action", "popup-1", "allow"];
    vec![(
        act_on_emulator("once-popup", &paths, &args),
        Platform::Android,
    )]
}

/// An app whose process is gone at the first look, on an emulator and on
/// a simulator; with `--reclaim` on the emulator only.
fn terminate(reclaim: bool) -> Vec<(Value, Platform)> {
    let flag: &[&str] = if reclaim { &["--reclaim"] } else { &[] };
    let host = Host::new("once-stop-emulator");
    host.adb(&format!("{}\n*pidof*) exit 1;;\n{USERS}", listed()));
    let mut args = vec![
        "sim",
        "terminate",
        "--device",
        EMULATOR,
        "--app",
        APP,
        "--json",
    ];
    args.extend(flag);
    // `--reclaim` reads the process list its own way, and says no lookedMs
    let out = host.run(&args);
    let mut said = vec![(object(&out, &args.join(" ")), Platform::Android)];
    if !reclaim {
        let host = Host::new("once-stop-simulator");
        let job = format!("UIKitApplication:{APP}[ab12][rb-legacy]");
        host.xcrun(&format!(
            "simctl\\ spawn*launchctl\\ list*) printf '%s\\t0\\t%s\\n' - '{job}'; exit 0;;\n{}",
            simulator(&host)
        ));
        let args = ["sim", "terminate", "--device", SIMULATOR, "--app", APP];
        said.push((done(&host, &args), Platform::Ios));
    }
    said
}

/// A screen read awake after the wake key, and one read off and locked
/// after the sleep key, on an emulator; a simulator whose lock state is
/// read locked.
fn wake_and_lock() -> Vec<(Value, Platform)> {
    let (woken, _) = result_with(
        "once-wake",
        "*dumpsys*power*) echo '  mWakefulness=Awake';;",
        &["wake", "--device", EMULATOR],
    );
    let (slept, _) = result_with(
        "once-sleep",
        "*dumpsys*power*) echo '  mWakefulness=Asleep';;\n\
         *dumpsys*window*) echo '    isKeyguardShowing=true';;\n\
         *get-disabled*) echo false;;",
        &["lock", "--device", EMULATOR],
    );
    assert_eq!(slept["after"]["locked"], true, "{slept}");
    let host = Host::new("once-lock-simulator");
    host.xcrun(&format!(
        "simctl\\ spawn*lockstate*) echo 'com.apple.springboard.lockstate 1'; exit 0;;\n{}",
        simulator(&host)
    ));
    let locked = done(&host, &["sim", "lock", "--device", SIMULATOR]);
    vec![
        (woken, Platform::Android),
        (slept, Platform::Android),
        (locked, Platform::Ios),
    ]
}

/// A switch set on an emulator, and the app, asked through its runner,
/// reading it at the first look.
fn accessibility_app_side() -> Vec<(Value, Platform)> {
    let host = Host::new("once-accessibility");
    host.adb(&emulator_settings(
        &host,
        0,
        "secure.font_weight_adjustment=0",
        "secure.font_weight_adjustment=300",
    ));
    let app_reads = (
        "/accessibility",
        json(serde_json::json!({ "touchExploration": true })),
    );
    let (port, _) = runner(&[app_reads], ok());
    // held by a process that has ended, as the command takes the device's lease
    let runner_up = smix_lease::Resource::AndroidRunner {
        port,
        serial: EMULATOR.into(),
        proc: smix_lease::store::identify_self(),
        bundle: None,
    };
    recorded(&host, EMULATOR, runner_up);
    let args = [
        "sim",
        "accessibility",
        "--device",
        EMULATOR,
        "--bold-text",
        "on",
    ];
    let (said, _) = changed(&host, &args);
    assert_eq!(said["after"]["app"]["touchExploration"], true, "{said}");
    vec![(said, Platform::Android)]
}

/// The software keyboard's return on an iPhone, the focus read moved at
/// the first look after it. A key such as tab reaches only the host's
/// hardware keyboard of a booted simulator, which no stand-in answers; the
/// result is made in the same place for every key that moves the focus.
fn press_key_focus() -> Vec<(Value, Platform)> {
    let m = machine("once-press-key");
    let state = |focused: Option<&str>| {
        let focused = focused
            .map(|id| serde_json::json!({"identifier": id, "label": id, "role": "textField"}));
        let state = serde_json::json!({
            "ok": true, "hardwareKeyboard": "not-connected", "device": "simulator",
            "udid": "0A000000-0000-4000-8000-0000000005C2", "focused": focused, "focusRead": true,
        });
        ("/keyboard-state", Answer::new("200 OK", state.to_string()))
    };
    let (port, _) = runner(&[state(Some("field")), state(None)], ok());
    let said = result_of(&m, &["press-key", "return", "--platform", "ios"], port);
    vec![(said, Platform::Ios)]
}

/// The results a read-back gives at `verified: true`, each with the
/// platform it ran on; empty where this file does not run it, said why.
fn verified_results(at: ReadOnceAt) -> Vec<(Value, Platform)> {
    match at {
        ReadOnceAt::HideKeyboard => hide_keyboard(),
        ReadOnceAt::WindowSize => window_size(),
        ReadOnceAt::SimLaunchWithRunner => launch_with_a_runner(),
        ReadOnceAt::SystemPopupAction => popup_action(),
        ReadOnceAt::SimTerminate => terminate(false),
        ReadOnceAt::SimTerminateReclaim => terminate(true),
        ReadOnceAt::WakeLock => wake_and_lock(),
        ReadOnceAt::AccessibilityAppSide => accessibility_app_side(),
        ReadOnceAt::PressKeyFocus => press_key_focus(),
        // the MCP server's result: run to `verified: true` by its own tests
        ReadOnceAt::McpLaunchApp => Vec::new(),
    }
}

#[test]
fn a_verified_result_says_read_once_exactly_where_the_table_does() {
    let mut run = 0;
    let mut said_once = 0;
    let mut places = 0;
    for at in ReadOnceAt::ALL {
        let results = verified_results(at);
        places += usize::from(!results.is_empty());
        for (said, on) in results {
            assert_eq!(said["verified"], true, "{at:?}: {said}");
            let want = at.says_read_once(on);
            assert_eq!(
                said.get("readOnce").is_some(),
                want,
                "{at:?} on {on:?}: {said}"
            );
            if want {
                assert_eq!(said["readOnce"], true, "{at:?}: {said}");
                said_once += 1;
            }
            run += 1;
        }
    }
    // nine places, the tenth in the MCP server's tests; twelve results, as
    // `sim terminate` runs on both platforms and the screen is woken and
    // locked. Without the flag: the popup on an emulator, read until it stays
    assert_eq!((places, run, said_once), (9, 12, 11));
}

#[test]
fn a_read_that_stays_or_that_was_not_verified_does_not_say_read_once() {
    // a launch on an emulator with no runner reads the app resumed until it stays
    let host = Host::new("once-not-launch");
    host.adb(&format!(
        "*resolve-activity*) echo '{APP}/.Main'; exit 0;;\n\
         *am\\ start*) echo 'Status: ok'; echo 'Activity: {APP}/.Main'; echo 'Complete'; exit 0;;\n\
         *dumpsys\\ activity*) echo '    ResumedActivity: ActivityRecord{{27c u0 {APP}/.Main t12}}'; \
         exit 0;;\n{USERS}\n{}",
        listed()
    ));
    let launched = done(
        &host,
        &["sim", "launch", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(launched["verified"], true, "{launched}");
    assert!(launched.get("readOnce").is_none(), "{launched}");

    // a launch on a simulator with no runner is not verified: nothing read once
    let host = Host::new("once-not-launch-sim");
    let job = format!("UIKitApplication:{APP}[ab12][rb-legacy]");
    host.xcrun(&format!(
        "simctl\\ launch*) echo '{APP}: 4242'; exit 0;;\n\
         simctl\\ spawn*launchctl\\ list*) printf '%s\\t0\\t%s\\n' 4242 '{job}'; exit 0;;\n{}",
        simulator(&host)
    ));
    let launched = done(
        &host,
        &["sim", "launch", "--device", SIMULATOR, "--app", APP],
    );
    assert_eq!(launched["verified"], false, "{launched}");
    assert!(launched.get("readOnce").is_none(), "{launched}");

    let (turned, _, _) =
        super::a_turn_is_read_until_it_stays::turned_to_portrait("once-not-turn", &["portrait"]);
    assert_eq!(turned["verified"], true, "{turned}");
    assert!(turned.get("readOnce").is_none(), "{turned}");

    // an app whose process never leaves: not verified, so nothing read once
    let host = Host::new("once-not-stopped");
    host.adb(&format!(
        "{}\n*pidof*) echo 4242; exit 0;;\n{USERS}",
        listed()
    ));
    let stayed = done(
        &host,
        &["sim", "terminate", "--device", EMULATOR, "--app", APP],
    );
    assert_eq!(stayed["verified"], false, "{stayed}");
    assert!(stayed.get("readOnce").is_none(), "{stayed}");
}

/// A popup on an emulator read gone after the press and listed again at a
/// later look: the app asked again, and the press is not verified.
#[test]
fn a_popup_read_gone_and_back_again_on_an_emulator_is_not_verified() {
    let camera = [("popup-1", "Allow camera?")];
    let paths = [
        ("/system-popups", popups(&camera)),
        ("/system-popups", popups(&[])),
        ("/system-popups", popups(&camera)),
    ];
    let args = ["system-popup-action", "popup-1", "allow"];
    let said = act_on_emulator("once-popup-back", &paths, &args);
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["verified"], false, "{said}");
    assert!(said.get("readOnce").is_none(), "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains("the popup titled \"Allow camera?\" was read gone after popup-1 was pressed")
            && why.contains("did not stay so for 0.5 s on end (once in the 3 s")
            && why.ends_with("it is listed again"),
        "the reason does not name both reads: {said}"
    );
}
