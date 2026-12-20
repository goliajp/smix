//! `smix wait-for --absent` answers only about a screen that held the app,
//! and `smix tree` says when the app's window was missing from what it read.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::plain_runner::{Answer, Asked, runner};
use std::process::Output;

const WHOLE: &str = r#""bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true"#;

/// The tree read right after `compose_input` was found (reduced): the
/// status bar's window alone.
fn status_bar_only() -> String {
    format!(
        r#"{{"rawType":"android.view.WindowRoot",{WHOLE},"unreadableWindows":0,"children":[{{"rawType":"android.widget.FrameLayout",{WHOLE},"window":{{"kind":"system","package":"com.android.systemui","focused":false}},"children":[{{"rawType":"android.widget.TextView","identifier":"clock","text":"4:47",{WHOLE},"children":[]}}]}}]}}"#
    )
}

fn the_app_without_the_input() -> String {
    format!(
        r#"{{"rawType":"android.view.WindowRoot",{WHOLE},"unreadableWindows":0,"children":[{{"rawType":"android.widget.FrameLayout",{WHOLE},"window":{{"kind":"application","package":"dev.smix.fixture","focused":true}},"children":[]}}]}}"#
    )
}

fn the_app_with_the_input() -> String {
    format!(
        r#"{{"rawType":"android.view.WindowRoot",{WHOLE},"unreadableWindows":0,"children":[{{"rawType":"android.widget.FrameLayout",{WHOLE},"window":{{"kind":"application","package":"dev.smix.fixture","focused":true}},"children":[{{"rawType":"android.widget.EditText","identifier":"compose_input",{WHOLE},"children":[]}}]}}]}}"#
    )
}

fn run(tag: &str, tree: String, args: &[&str]) -> Output {
    run_reading(tag, tree, false, args).0
}

/// [`run`] with text recognition that finds the needle, or not.
fn run_reading(tag: &str, tree: String, text_found: bool, args: &[&str]) -> (Output, Asked) {
    run_on(tag, tree, text_found, true, args)
}

/// [`run_reading`], the probe answering or not.
fn run_on(
    tag: &str,
    tree: String,
    text_found: bool,
    probe: bool,
    args: &[&str],
) -> (Output, Asked) {
    let (port, asked) = runner(
        &[
            ("/tree", Answer::new("200 OK", tree)),
            (
                "/find-text-by-ocr",
                Answer::new(
                    "200 OK",
                    if text_found {
                        r#"{"ok":true,"found":true,"frame":[0.4,0.45,0.2,0.05]}"#
                    } else {
                        r#"{"ok":true,"found":false}"#
                    },
                ),
            ),
            (
                "/display",
                Answer::new(
                    "200 OK",
                    r#"{"width":1080,"height":2400,"pixelsPerPoint":2.625}"#,
                ),
            ),
            (
                "/probe/tree",
                if probe {
                    Answer::new(
                        "200 OK",
                        r#"{"screen":[1080,2400],"roots":[{"id":1,"testTag":"compose_input","bounds":[0,300,1080,420],"children":[]}]}"#,
                    )
                } else {
                    Answer::new("404 Not Found", r#"{"ok":false}"#)
                },
            ),
        ],
        Answer::new("404 Not Found", r#"{"ok":false}"#),
    );
    let m = machine(tag);
    let port = port.to_string();
    let mut all: Vec<&str> = args.to_vec();
    all.extend(["--runner-port", &port]);
    let out = smix(&m, &all)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    std::fs::remove_dir_all(&m).unwrap();
    (out, asked)
}

const ABSENT: &[&str] = &[
    "wait-for",
    "id:compose_input",
    "--absent",
    "--timeout-ms",
    "500",
    "--platform",
    "android",
];

#[test]
fn an_absence_on_a_screen_without_the_app_is_no_answer() {
    let out = run("absent-unread", status_bar_only(), ABSENT);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("gone"),
        "{said}"
    );
    assert!(said.contains("SCREEN_NOT_READ"), "{said}");
    assert!(
        said.contains("only com.android.systemui (system)"),
        "{said}"
    );

    let mut json = ABSENT.to_vec();
    json.push("--json");
    let out = run("absent-unread-json", status_bar_only(), &json);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "{said}");
    assert!(!said.contains("\"found\""), "{said}");
    assert!(said.contains("SCREEN_NOT_READ"), "{said}");
    let v = first_object(&said);
    assert!(v["unreadLooks"].as_u64().is_some_and(|n| n >= 1), "{v}");
}

fn first_object(said: &str) -> serde_json::Value {
    serde_json::Deserializer::from_str(said)
        .into_iter()
        .next()
        .expect("an answer")
        .expect(said)
}

#[test]
fn an_absence_that_timed_out_on_a_read_screen_says_how_many_looks_were_unread() {
    let mut json = ABSENT.to_vec();
    json.push("--json");
    let out = run("absent-there-json", the_app_with_the_input(), &json);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "{said}");
    let v = first_object(&said);
    assert_eq!(v["found"], true, "{v}");
    assert_eq!(v["unreadLooks"], 0, "{v}");
}

const ABSENT_TEXT: &[&str] = &[
    "wait-for",
    "ocrText:Welcome",
    "--absent",
    "--timeout-ms",
    "300",
    "--platform",
    "android",
    "--json",
];

#[test]
fn an_absence_read_off_the_pixels_has_no_unread_look() {
    let (out, _) = run_reading("absent-text-gone", status_bar_only(), false, ABSENT_TEXT);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{}", text(&out));
    let v = first_object(&said);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["applicationWindows"], serde_json::Value::Null, "{v}");
    assert_eq!(v["unreadLooks"], 0, "{v}");

    let (out, _) = run_reading("absent-text-there", status_bar_only(), true, ABSENT_TEXT);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!out.status.success(), "{said}");
    let v = first_object(&said);
    assert_eq!(v["found"], true, "{v}");
    assert_eq!(v["unreadLooks"], 0, "{v}");
}

#[test]
fn an_absence_on_a_read_screen_says_how_it_was_read() {
    let mut json = ABSENT.to_vec();
    json.push("--json");
    let out = run("absent-read", the_app_without_the_input(), &json);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{}", text(&out));
    let v: serde_json::Value = serde_json::Deserializer::from_str(&said)
        .into_iter()
        .next()
        .expect("an answer")
        .expect(&said);
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["found"], false, "{v}");
    assert_eq!(v["applicationWindows"], 1, "{v}");
    assert_eq!(v["unreadLooks"], 0, "{v}");
}

#[test]
fn a_tree_without_the_app_says_so_first() {
    let out = run("tree-unread", status_bar_only(), &["tree"]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        said.starts_with(
            "# no application window is in this tree: only com.android.systemui (system)"
        ),
        "{said}"
    );
    let out = run("tree-app", the_app_without_the_input(), &["tree"]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!said.contains("no application window"), "{said}");
    let out = run(
        "tree-probe",
        status_bar_only(),
        &["tree", "--reader", "probe"],
    );
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(!said.contains("no application window"), "{}", text(&out));
}

#[test]
fn a_tree_in_json_counts_its_application_windows() {
    let out = run("tree-json", status_bar_only(), &["tree", "--json"]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let v: serde_json::Value = serde_json::from_str(said.trim()).expect(&said);
    assert_eq!(v["applicationWindows"], 0, "{v}");
}

const FIND: &[&str] = &["find", "id:compose_input", "--platform", "android"];

fn trees(asked: &Asked) -> usize {
    asked.methods().iter().filter(|m| *m == "GET /tree").count()
}

#[test]
fn a_find_on_a_screen_without_the_app_is_no_answer() {
    let (out, asked) = run_on("find-unread", status_bar_only(), false, false, FIND);
    let said = text(&out);
    assert!(!out.status.success(), "{said}");
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("exists="),
        "{said}"
    );
    assert!(said.contains("SCREEN_NOT_READ"), "{said}");
    assert!(trees(&asked) >= 2, "looked {} times", trees(&asked));
}

#[test]
fn a_find_on_a_read_screen_answers_at_its_first_look() {
    let (out, asked) = run_on(
        "find-read-gone",
        the_app_without_the_input(),
        false,
        false,
        FIND,
    );
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("exists=false"),
        "{}",
        text(&out)
    );
    assert_eq!(trees(&asked), 1, "{:?}", asked.methods());
    let (out, asked) = run_on(
        "find-read-there",
        the_app_with_the_input(),
        false,
        false,
        FIND,
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("exists=true"),
        "{}",
        text(&out)
    );
    assert_eq!(trees(&asked), 1, "{:?}", asked.methods());
}
