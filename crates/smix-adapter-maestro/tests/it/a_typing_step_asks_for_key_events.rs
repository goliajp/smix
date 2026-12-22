//! `forceKeyEvents: true` on a typing step is read as the step's own option:
//! it comes back as it went out, names no element, and lets a mapping with
//! no target mean the focused field.

use crate::plain_runner::{Answer, runner};
use serde_json::json;
use smix_adapter_maestro::{
    Adapter, InputSecretArgs, InputTextIntoArgs, PasteTextArgs, RunError, Step, emit_flow_yaml,
    parse_flow_yaml,
};
use smix_sdk::{AndroidDeviceControl, AndroidDriver, App, HttpRunnerClient};

fn steps(body: &str) -> Vec<Step> {
    parse_flow_yaml(&format!("appId: com.t\n---\n{body}"))
        .unwrap_or_else(|e| panic!("{body}: {e}"))
        .steps
}

fn refusal(body: &str) -> String {
    match parse_flow_yaml(&format!("appId: com.t\n---\n{body}")) {
        Ok(flow) => panic!("{body} parsed as {:?}", flow.steps),
        Err(e) => e.to_string(),
    }
}

fn typed(selector: smix_sdk::Selector, reads: Option<&str>) -> Step {
    Step::InputTextInto(InputTextIntoArgs {
        selector,
        text: "hi".into(),
        reads: reads.map(str::to_string),
        force_key_events: true,
    })
}

fn secret(selector: Option<smix_sdk::Selector>, reads_secret: Option<&str>) -> Step {
    Step::InputSecret(InputSecretArgs {
        selector,
        env: "PW".into(),
        reads_secret: reads_secret.map(str::to_string),
        set: false,
        force_key_events: true,
    })
}

fn pasted(reads: Option<&str>) -> Step {
    Step::PasteText(PasteTextArgs {
        text: Some("hi".into()),
        reads: reads.map(str::to_string),
        force_key_events: true,
    })
}

#[test]
fn the_key_is_read_on_every_typing_step_and_written_back() {
    let id = || smix_sdk::id("note");
    let rows = [
        (
            "- inputText: { id: note, text: hi, forceKeyEvents: true }\n",
            typed(id(), None),
        ),
        (
            "- inputText: { id: note, text: hi, method: type, forceKeyEvents: true, reads: Hi }\n",
            typed(id(), Some("Hi")),
        ),
        (
            "- inputText: { text: hi, forceKeyEvents: true }\n",
            typed(smix_sdk::focused(), None),
        ),
        (
            "- inputText: { id: note, secret: PW, forceKeyEvents: true }\n",
            secret(Some(id()), None),
        ),
        (
            "- inputText: { secret: PW, readsSecret: R, forceKeyEvents: true }\n",
            secret(None, Some("R")),
        ),
        (
            "- pasteText: { text: hi, forceKeyEvents: true }\n",
            pasted(None),
        ),
        (
            "- pasteText: { text: hi, reads: Hi, forceKeyEvents: true }\n",
            pasted(Some("Hi")),
        ),
    ];
    let mut walked = 0;
    for (body, want) in rows {
        let read = steps(body);
        assert_eq!(read, [want], "{body}");
        let written = emit_flow_yaml(&read, "com.t").unwrap_or_else(|e| panic!("{body}: {e:?}"));
        assert_eq!(
            written.matches("forceKeyEvents: true").count(),
            1,
            "{written}"
        );
        let again = parse_flow_yaml(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
        assert_eq!(again.steps, read, "{written}");
        walked += 1;
    }
    assert_eq!(walked, 7);
}

#[test]
fn a_step_that_says_false_is_the_step_without_the_key() {
    for (with, without) in [
        (
            "- inputText: { id: note, text: hi, forceKeyEvents: false }\n",
            "- inputText: { id: note, text: hi }\n",
        ),
        (
            "- pasteText: { text: hi, reads: Hi, forceKeyEvents: false }\n",
            "- pasteText: { text: hi, reads: Hi }\n",
        ),
    ] {
        assert_eq!(steps(with), steps(without));
    }
}

#[test]
fn setting_the_text_and_forcing_its_keys_are_refused_together() {
    for what in ["text: hi", "secret: PW"] {
        let said = refusal(&format!(
            "- inputText: {{ id: note, {what}, method: setText, forceKeyEvents: true }}\n"
        ));
        assert!(said.contains("`forceKeyEvents`"), "{said}");
        assert!(said.contains("`method: setText`"), "{said}");
        assert!(said.contains("not both"), "{said}");
    }
}

#[test]
fn a_mapping_with_no_target_still_needs_a_reason() {
    for body in [
        "- inputText: { text: hi }\n",
        "- inputText: { text: hi, forceKeyEvents: false }\n",
    ] {
        let said = refusal(body);
        assert!(said.contains("mapping form needs a target"), "{said}");
    }
    for body in [
        "- pasteText: { text: hi }\n",
        "- pasteText: { text: hi, forceKeyEvents: false }\n",
    ] {
        let said = refusal(body);
        assert!(said.contains("pasteText.reads"), "{said}");
    }
}

#[test]
fn the_key_takes_true_or_false() {
    for (verb, more) in [("inputText", "id: note, "), ("pasteText", "")] {
        let said = refusal(&format!(
            "- {verb}: {{ {more}text: hi, forceKeyEvents: \"yes\" }}\n"
        ));
        assert!(said.contains(&format!("{verb}.forceKeyEvents")), "{said}");
        assert!(said.contains("true or false"), "{said}");
    }
}

#[test]
fn erase_text_has_no_such_key_and_the_reference_says_why() {
    let said = refusal("- eraseText: { forceKeyEvents: true }\n");
    assert!(said.contains("eraseText"), "{said}");

    let page = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/ai-guide/02-yaml-reference.md"
    ))
    .expect("the reference page");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let sentence = "`eraseText` has no `forceKeyEvents` key: it presses the Delete key, once per \
                    character, and sends no fill request that could be put in key-events mode.";
    assert_eq!(page.matches(sentence).count(), 1, "{sentence}");
}

/// What the Android runner says of a text `input text` cannot type, read
/// from its source: the words smix rewrites are its own.
fn the_runner_s_refusal() -> String {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../android-runner/app/src/main/kotlin/dev/smix/runner/InputDispatch.kt"
    ))
    .expect("the runner's source");
    let (_, arm) = source.split_once("!typable ->").expect("the arm");
    let (arm, _) = arm.split_once("else -> null").expect("the arm's end");
    arm.split('"').skip(1).step_by(2).collect()
}

#[tokio::test]
async fn a_text_android_cannot_send_as_keys_names_what_asked_for_keys() {
    let refusal = the_runner_s_refusal();
    assert_eq!(refusal.matches("drop --force-key-events").count(), 1);
    let field = json!({
        "identifier": "name", "label": "Name", "rawType": "textField", "role": "textField",
        "enabled": true, "selected": false, "hasFocus": true, "visible": true,
        "bounds": {"x": 20, "y": 30, "w": 100, "h": 40}, "children": []
    });
    let screen = json!({
        "rawType": "application", "enabled": true, "selected": false, "hasFocus": false,
        "visible": true, "bounds": {"x": 0, "y": 0, "w": 400, "h": 800}, "children": [field]
    });
    let ok = |body: serde_json::Value| Answer::new("200 OK", body.to_string());
    let refused = json!({"ok": false, "error": "bad_request", "message": refusal});
    const BOTH: &str = "drop `forceKeyEvents` (and --force-key-events, if the run has it) ";
    let mut walked = 0;
    for (key, flag, named, unnamed) in [
        (
            ", forceKeyEvents: true",
            false,
            BOTH,
            "drop --force-key-events",
        ),
        (
            ", forceKeyEvents: true",
            true,
            BOTH,
            "drop --force-key-events",
        ),
        ("", true, "drop --force-key-events ", "forceKeyEvents"),
    ] {
        let (port, _) = runner(
            &[
                ("/tree", ok(screen.clone())),
                (
                    "/display",
                    ok(json!({"width": 400, "height": 800, "pixelsPerPoint": 1})),
                ),
                (
                    "/tap-at-norm-coord",
                    ok(json!({"ok": true, "complete": true})),
                ),
                (
                    "/clear-text",
                    ok(
                        json!({"ok": true, "status": "ok", "held": 0, "heldLength": 0,
                        "beforeLength": 0, "focusJudged": "in"}),
                    ),
                ),
                (
                    "/input-text",
                    Answer::new("400 Bad Request", refused.to_string()),
                ),
            ],
            Answer::new("404 Not Found", ""),
        );
        let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
        client.set_session_id("test-session");
        let app = App::new_with(
            Box::new(AndroidDriver::new(client)),
            Box::new(AndroidDeviceControl::new()),
        )
        .with_force_key_events(flag);
        let flow = parse_flow_yaml(&format!(
            "appId: com.t\n---\n- inputText: {{ id: name, text: \"café\"{key} }}\n"
        ))
        .expect("the flow parses");
        let base = tempfile::tempdir().expect("a base directory");
        let ran = Adapter::new(&app, base.path().to_path_buf())
            .run(&flow)
            .await;
        let Err(RunError::Sdk(failure)) = ran else {
            panic!("{ran:?}");
        };
        let said = failure.to_string();
        assert_eq!(said.matches(named).count(), 1, "{said}");
        assert_eq!(said.matches(unnamed).count(), 0, "{said}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}
