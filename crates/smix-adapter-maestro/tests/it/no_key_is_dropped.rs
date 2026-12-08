//! A key the parser accepts is a key something reads.
//!
//! Each case here once parsed with a key left on the floor: a second way
//! to find the element beside an `id`, a value of a type the reader skipped
//! past, a stray key inside a nested mapping. The step ran as if the key
//! had not been written.

use smix_adapter_maestro::{Flow, parse_flow_yaml, set_ai_assertions_override};
use smix_verbs::{STEP_REFUSED, VERB_KEYS};

fn parse(step: &str) -> Result<Flow, String> {
    // the AI tier refuses at parse time unless it is on, before any key is read
    set_ai_assertions_override(Some(true));
    let parsed = parse_flow_yaml(&format!("appId: com.t\n---\n- {step}\n"));
    set_ai_assertions_override(None);
    parsed.map_err(|e| e.to_string())
}

/// The cases that were accepted, or refused without the words that say
/// why; one line, so a red run shows all of them.
fn not_refused(cases: &[(&str, &str)]) -> Vec<String> {
    let mut out = Vec::new();
    for (step, says) in cases {
        match parse(step) {
            Ok(_) => out.push(format!("accepted `{step}`")),
            Err(said) if !said.contains(says) => {
                out.push(format!("`{step}` does not say {says:?}: {said}"));
            }
            Err(_) => {}
        }
    }
    out
}

#[test]
fn a_selector_key_beside_another_is_read_or_refused() {
    let cases = [
        ("tapOn: { id: a, ocrText: OK }", "`ocrText`"),
        ("assertVisible: { id: a, ocrText: OK }", "`ocrText`"),
        (
            "assertVisible: { id: a, fallback: [{ text: b }] }",
            "`fallback`",
        ),
        (
            "tapOn: { label: a, anchored: { anchor: { id: b }, dx: 0, dy: 0 } }",
            "`anchored`",
        ),
        (
            "assertVisible: { id: a, localizedText: { en: OK } }",
            "`localizedText`",
        ),
        ("assertVisible: { role: button, ocrText: OK }", "`ocrText`"),
        ("assertVisible: { id: a, name: OK }", "beside `role`"),
        ("tapOn: { id: a, name: OK }", "beside `role`"),
        (
            "tapOn: { fallback: [{ point: \"50%,50%\", id: a }] }",
            "`id` does not go with `point`",
        ),
        (
            "assertVisible: { fallback: [{ id: a }], below: { id: b } }",
            "`below` does not go with `fallback`",
        ),
        (
            "tapOn: { anchored: { anchor: { id: b }, dx: 0, dy: 0 }, nth: 1 }",
            "`nth` does not go with `anchored`",
        ),
        ("assertVisible: { id: a, nth: 1, index: 2 }", "nth / index"),
        (
            "assertVisible: { localizedText: { en: OK }, localized_text: { en: OK } }",
            "localizedText / localized_text",
        ),
        (
            "tapOn: { anchored: { anchor: { id: b }, dx: 0, dy: 0 }, anchorRelative: { anchor: { id: b }, dx: 0, dy: 0 } }",
            "anchored / anchorRelative",
        ),
    ];
    let bad = not_refused(&cases);
    assert!(
        bad.is_empty(),
        "{} of {}: {}",
        bad.len(),
        cases.len(),
        bad.join("; ")
    );
}

#[test]
fn a_role_beside_an_id_narrows_the_match() {
    let plain = parse("assertVisible: { id: a }").expect("an id parses");
    for step in [
        "assertVisible: { id: a, role: button }",
        "tapOn: { id: a, role: button }",
        "assertVisible: { text: OK, role: button }",
        "assertVisible: { label: OK, role: button, name: OK }",
    ] {
        let flow = parse(step).unwrap_or_else(|e| panic!("`{step}`: {e}"));
        let read = format!("{flow:?}");
        assert!(read.contains("Button"), "`{step}` dropped the role: {read}");
    }
    assert!(!format!("{plain:?}").contains("Button"));
}

#[test]
fn a_key_with_a_value_of_the_wrong_type_is_refused() {
    let cases = [
        ("assertVisible: { id: a, text: { flags: i } }", "regex"),
        ("assertVisible: { id: a, text: 5 }", ".text"),
        ("assertVisible: { text: a, id: 5 }", ".id"),
        ("assertVisible: { id: a, label: 5 }", ".label"),
        ("assertVisible: { id: a, first: \"1\" }", ".first"),
        ("assertVisible: { id: a, last: 1 }", ".last"),
        ("assertVisible: { id: a, nth: one }", ".nth"),
        ("tapOn: { id: a, optional: maybe }", "tapOn.optional"),
        ("tapOn: { point: [0.5, 0.5] }", "tapOn.point"),
        (
            "longPressOn: { id: a, duration: long }",
            "longPressOn.duration",
        ),
        (
            "longPressOn: { id: a, captureDuring: 1 }",
            "longPressOn.captureDuring",
        ),
        ("launchApp: { appId: 5 }", "launchApp.appId"),
        ("launchApp: { clearState: \"yes\" }", "launchApp.clearState"),
        ("launchApp: { clearKeychain: 1 }", "launchApp.clearKeychain"),
        ("launchApp: { stopApp: 0 }", "launchApp.stopApp"),
        (
            "launchApp: { waitForInteractiveMs: soon }",
            "launchApp.waitForInteractiveMs",
        ),
        (
            "clearUserDefaults: { keys: [a], bundleId: 5 }",
            "clearUserDefaults.bundleId",
        ),
        (
            "resetAppData: { url: \"a://b\", timeoutMs: soon }",
            "resetAppData.timeoutMs",
        ),
        ("fixture: { id: a, timeoutMs: soon }", "fixture.timeoutMs"),
        (
            "expect: { visible: { id: a }, timeoutMs: soon }",
            "expect.timeoutMs",
        ),
        ("expect: { signals: [a], order: sideways }", "expect.order"),
        (
            "expect: { signal: { regex: a, level: 5 } }",
            "expect.signal.level",
        ),
        (
            "swipe: { direction: 5, from: \"10%,10%\", to: \"20%,20%\" }",
            "swipe.direction",
        ),
        ("takeScreenshot: { name: 5 }", "takeScreenshot.name"),
        (
            "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2 }, color: 5 } }] }",
            "color",
        ),
    ];
    let bad = not_refused(&cases);
    assert!(
        bad.is_empty(),
        "{} of {}: {}",
        bad.len(),
        cases.len(),
        bad.join("; ")
    );
    let header = parse_flow_yaml("appId: 5\n---\n- back\n");
    assert!(
        header.is_err(),
        "a header's `appId: 5` was read as no app id"
    );
}

#[test]
fn a_nested_mapping_refuses_a_key_it_does_not_read() {
    let cases = [
        (
            "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2 }, colour: red } }] }",
            "unknown key `colour`",
        ),
        (
            "takeScreenshot: { name: s, annotate: [{ circle: { at: { x: 1, y: 2, z: 3 } } }] }",
            "unknown key `z`",
        ),
        (
            "takeScreenshot: { name: s, annotate: [{ line: { from: { x: 1, y: 2, nx: 0.5, ny: 0.5 }, to: { x: 3, y: 4 } } }] }",
            "x, y",
        ),
        (
            "pinch: { at: \"50%,50%\", from: 1, to: 2, pan: { x: 0.1, y: 0, z: 1 } }",
            "unknown key `z`",
        ),
        (
            "resetAppData: { url: \"a://b\", waitFor: { logLinePattern: done, sleepMs: 500 } }",
            "logLinePattern / sleepMs",
        ),
        (
            "expect: { signal: { regex: a, timeoutMs: 5 }, timeoutMs: 6 }",
            "`timeoutMs` is given inside `signal` and beside it",
        ),
        (
            "expect: { signal: a, window: { sinceRun: 5 } }",
            "expect.window",
        ),
    ];
    let bad = not_refused(&cases);
    assert!(
        bad.is_empty(),
        "{} of {}: {}",
        bad.len(),
        cases.len(),
        bad.join("; ")
    );
}

#[test]
fn a_verb_without_a_mapping_refuses_a_per_step_key_by_name() {
    let mut bad = Vec::new();
    let mut cells = 0;
    for row in VERB_KEYS.iter().filter(|r| r.known().is_empty()) {
        if matches!(row.keys, smix_verbs::Keys::Open(_)) {
            continue;
        }
        for (key, why) in STEP_REFUSED {
            let step = format!("{}: {{ {key}: true }}", row.verb);
            match parse(&step) {
                Ok(_) => bad.push(format!("accepted `{step}`")),
                Err(said) if !said.contains(why) => bad.push(format!("`{step}`: {said}")),
                Err(_) => {}
            }
            cells += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {cells}: {}",
        bad.len(),
        bad.join("; ")
    );
    // the verbs with no mapping form, each with `label` and `optional`
    assert_eq!(cells, 2 * 17, "walked {cells} cells");
}

#[test]
fn stop_app_and_terminate_take_the_same_values() {
    let named = parse("killApp: com.other").expect("killApp with an app id");
    for step in [
        "stopApp: com.other",
        "terminate: com.other",
        "stopApp: { appId: com.other }",
        "terminate: { appId: com.other }",
    ] {
        match parse(step) {
            Ok(flow) => assert_eq!(flow, named, "`{step}` does not stop the named app"),
            Err(said) => panic!("`{step}` is refused: {said}"),
        }
    }
    let bare = parse("stopApp").expect("bare stopApp");
    assert_eq!(parse("terminate").expect("bare terminate"), bare);
    assert_ne!(bare, named);
    let said = parse("terminate: { appid: com.other }").expect_err("a typo");
    assert!(
        said.contains("terminate") && !said.contains("killApp"),
        "the refusal names a verb the flow did not write: {said}"
    );
}
