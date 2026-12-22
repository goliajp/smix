//! A name that was never set reads as undefined: a condition is decided
//! with it, a text that comes to it is refused, and the step says the name.

use super::*;
use smix_adapter_maestro::RunReport;
use std::sync::Arc;

const TAP: &str = "    commands:\n      - tapOn: x\n";

struct Ran {
    result: Result<RunReport, RunError>,
    /// What the run printed as warnings, in order.
    printed: Vec<String>,
}

async fn ran(app: &MockApp, body: &str) -> Ran {
    let printed: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = Arc::clone(&printed);
    let flow = parse_inline(&format!("appId: com.t.u\n---\n{body}"));
    let result = Adapter::new(app, fixtures_dir())
        .with_warn(move |w| heard.lock().unwrap().push(w.to_string()))
        .run(&flow)
        .await;
    let printed = printed.lock().unwrap().clone();
    Ran { result, printed }
}

fn note(place: &str, name: &str) -> String {
    format!("step 1, {place}: `{name}` was never set, so it reads as undefined")
}

/// The notes of a run, the skips' own lines left out, after both places that
/// say them were held against each other.
fn notes(ran: &Ran) -> Vec<String> {
    let of = |all: &[String]| -> Vec<String> {
        all.iter()
            .filter(|w| w.contains("never set"))
            .cloned()
            .collect()
    };
    let report = ran.result.as_ref().expect("the run passes");
    assert_eq!(of(&report.warnings), of(&ran.printed));
    of(&ran.printed)
}

fn failure(ran: Ran) -> ExpectationFailure {
    match ran.result {
        Err(RunError::Sdk(f)) => f,
        other => panic!("expected the step to fail, got {other:?}"),
    }
}

/// Every form of a condition, by the place its note names.
fn conditions(expr: &str) -> [(&'static str, String); 4] {
    [
        (
            "runFlow.when.true",
            format!("- runFlow:\n    when:\n      true: \"{expr}\"\n{TAP}"),
        ),
        (
            "repeat.while.true",
            format!("- repeat:\n    times: 1\n    while:\n      true: \"{expr}\"\n{TAP}"),
        ),
        (
            "repeat.while",
            format!("- repeat:\n    times: 1\n    while: \"{expr}\"\n{TAP}"),
        ),
        (
            "runFlow.when.true",
            format!("- runFlow:\n    when:\n      true: \"{expr}\"\n    file: swipe_only.yaml\n"),
        ),
    ]
}

#[tokio::test]
async fn every_condition_on_a_name_never_set_is_not_met_and_says_the_name() {
    let mut walked = 0;
    for (expr, name) in [
        ("${output.missing}", "output.missing"),
        ("${output.missing == 'yes'}", "output.missing"),
        ("${!!MISSING}", "MISSING"),
        ("${MISSING > 3}", "MISSING"),
        ("${MISSING && true}", "MISSING"),
    ] {
        for (place, yaml) in conditions(expr) {
            let app = MockApp::new();
            let ran = ran(&app, &yaml).await;
            assert_eq!(notes(&ran), [note(place, name)], "{yaml}");
            assert_eq!(app.calls(), [], "{yaml}");
            walked += 1;
        }
    }
    assert_eq!(walked, 20);
}

#[tokio::test]
async fn a_condition_met_with_a_name_never_set_runs_and_says_the_name() {
    let mut walked = 0;
    for expr in [
        "${!output.missing}",
        "${output.missing == null}",
        "${output.missing != 'yes'}",
    ] {
        for (place, yaml) in conditions(expr).into_iter().take(3) {
            let app = MockApp::new();
            let ran = ran(&app, &yaml).await;
            assert_eq!(notes(&ran), [note(place, "output.missing")], "{yaml}");
            assert_eq!(taps(&app), 1, "{yaml}");
            walked += 1;
        }
    }
    assert_eq!(walked, 9);
}

#[tokio::test]
async fn a_default_and_a_side_not_evaluated_give_no_note() {
    let mut walked = 0;
    for (expr, runs) in [
        ("${output.missing || 'yes'}", 1),
        ("${MISSING || OTHER || 'yes'}", 1),
        ("${(MISSING || 'yes') == 'yes'}", 1),
        ("${MISSING || false}", 0),
        ("${true || output.missing}", 1),
        ("${false && MISSING}", 0),
    ] {
        for (_, yaml) in conditions(expr).into_iter().take(3) {
            let app = MockApp::new();
            let ran = ran(&app, &yaml).await;
            assert_eq!(notes(&ran), Vec::<String>::new(), "{yaml}");
            assert_eq!(taps(&app), runs, "{yaml}");
            walked += 1;
        }
    }
    assert_eq!(walked, 18);
}

/// The skip is what the condition decides here: a script that is reached
/// fails, since there is no JS runtime.
#[tokio::test]
async fn a_run_script_whose_condition_names_nothing_set_is_skipped() {
    let script = |expr: &str| {
        format!("- runScript:\n    file: seed.js\n    when:\n      true: \"{expr}\"\n")
    };
    let app = MockApp::new();
    let skipped = ran(&app, &script("${SEED == 'yes'}")).await;
    assert_eq!(notes(&skipped), [note("runScript.when.true", "SEED")]);
    let reason = skip_reason(skipped.result.as_ref().expect("the run passes"));
    assert!(reason.contains("when.true"), "{reason}");
    let reached = failure(ran(&app, &script("${!SEED}")).await);
    assert!(reached.message.contains("runScript"), "{reached}");
}

/// Around it, text makes a name never set the letters `undefined`, as in
/// maestro, and those are true beside others.
#[tokio::test]
async fn text_beside_a_name_never_set_makes_the_condition_hold() {
    let app = MockApp::new();
    let yaml = format!("- runFlow:\n    when:\n      true: \"x${{output.missing}}\"\n{TAP}");
    let ran = ran(&app, &yaml).await;
    assert_eq!(notes(&ran), [note("runFlow.when.true", "output.missing")]);
    assert_eq!(taps(&app), 1);
}

#[tokio::test]
async fn an_assert_true_of_a_name_never_set_fails_its_assertion_by_name() {
    let mut walked = 0;
    for (expr, name) in [
        ("${output.missing}", "`output.missing` was never set"),
        ("${MISSING == 'yes'}", "`MISSING` was never set"),
        ("output.missing > 0", "`output.missing` was never set"),
        ("${A || B}", "`A` and `B` were never set"),
    ] {
        let app = MockApp::new();
        let f = failure(ran(&app, &format!("- assertTrue: \"{expr}\"\n")).await);
        assert_eq!(f.code, FailureCode::AssertionFailed, "{f}");
        assert!(f.message.contains(name), "{f}");
        assert_eq!(f.cause, smix_sdk::Cause::Flow, "{f}");
        walked += 1;
    }
    assert_eq!(walked, 4);

    let app = MockApp::new();
    let plain = failure(ran(&app, "- assertTrue: \"${1 > 2}\"\n").await);
    assert!(!plain.message.contains("never set"), "{plain}");
    assert_eq!(plain.cause, smix_sdk::Cause::App, "{plain}");
    let passed = ran(&app, "- assertTrue: \"${!output.missing}\"\n").await;
    assert_eq!(notes(&passed), [note("assertTrue", "output.missing")]);
}

#[tokio::test]
async fn a_repeat_that_checks_many_times_says_the_name_once() {
    let app = MockApp::new();
    let yaml = format!("- repeat:\n    times: 5\n    while: \"${{!output.done}}\"\n{TAP}");
    let ran = ran(&app, &yaml).await;
    assert_eq!(taps(&app), 5);
    assert_eq!(notes(&ran), [note("repeat.while", "output.done")]);
}

/// The steps that put a text on the device or in the environment.
fn texts(value: &str) -> [(&'static str, String); 9] {
    [
        ("inputText", format!("- inputText: \"{value}\"\n")),
        (
            "inputText",
            format!("- inputText:\n    text: \"{value}\"\n    id: f\n"),
        ),
        (
            "inputText.reads",
            format!("- inputText:\n    text: hi\n    id: f\n    reads: \"{value}\"\n"),
        ),
        ("pasteText", format!("- pasteText: \"{value}\"\n")),
        (
            "pasteText.reads",
            format!("- pasteText:\n    text: hi\n    reads: \"{value}\"\n"),
        ),
        ("setClipboard", format!("- setClipboard: \"{value}\"\n")),
        ("openLink", format!("- openLink: \"{value}\"\n")),
        (
            "runFlow.env.GREETING",
            format!("- runFlow:\n    env:\n      GREETING: \"{value}\"\n{TAP}"),
        ),
        (
            "assertScreenshot.thresholdPercentage",
            format!("- assertScreenshot:\n    path: a.png\n    thresholdPercentage: \"{value}\"\n"),
        ),
    ]
}

#[tokio::test]
async fn a_text_that_comes_to_a_name_never_set_is_refused_by_name() {
    let mut walked = 0;
    for (value, name) in [
        ("${output.missing}", "undefined variable: output.missing"),
        ("a ${MISSING} b", "undefined variable: MISSING"),
        ("${true && MISSING}", "undefined variable: MISSING"),
        ("${A || B}", "undefined variable: A, B"),
    ] {
        for (_, yaml) in texts(value) {
            let app = MockApp::new();
            let ran = ran(&app, &yaml).await;
            assert_eq!(app.calls(), [], "{yaml}");
            let f = failure(ran);
            assert_eq!(f.code, FailureCode::DriverError, "{f}");
            assert_eq!(f.cause, smix_sdk::Cause::Flow, "{f}");
            assert!(f.message.contains(name), "{f}");
            walked += 1;
        }
    }
    assert_eq!(walked, 36);
}

/// A name inside a comparison leaves a text to write, and the step says it
/// under the key that holds it. A percentage is a number, which no
/// comparison is, so it is left out.
#[tokio::test]
async fn a_text_that_only_compares_a_name_never_set_is_written_with_a_note() {
    let mut walked = 0;
    for (place, yaml) in texts("${MISSING == 'a'}").into_iter().take(8) {
        let app = MockApp::new();
        let ran = ran(&app, &yaml).await;
        assert_eq!(notes(&ran), [note(place, "MISSING")], "{yaml}");
        walked += 1;
    }
    assert_eq!(walked, 8);
}

/// Maestro's own reason for an undeclared name being undefined.
#[tokio::test]
async fn a_text_with_a_default_is_written_without_a_note() {
    let app = MockApp::new();
    let ran = ran(
        &app,
        "- setClipboard: \"${MY_ENV_VAR || 'default-value'}\"\n",
    )
    .await;
    assert_eq!(notes(&ran), Vec::<String>::new());
    assert_eq!(
        app.calls(),
        [MockCall::SetClipboard("default-value".into())]
    );
}

/// A subflow keeps a report of its own, and the run's holds the note too.
#[tokio::test]
async fn a_note_of_a_subflow_is_in_the_runs_warnings() {
    let dir = tempfile::tempdir().expect("a directory");
    let sub = format!(
        "appId: com.t.u\n---\n- runFlow:\n    when:\n      true: ${{output.missing}}\n{TAP}"
    );
    std::fs::write(dir.path().join("sub.yaml"), sub).expect("write the subflow");
    let app = MockApp::new();
    let report = Adapter::new(&app, dir.path().to_path_buf())
        .run(&parse_inline(
            "appId: com.t.u\n---\n- runFlow:\n    when:\n      platform: iOS\n    file: sub.yaml\n",
        ))
        .await
        .expect("the run passes");
    assert_eq!(
        report.warnings,
        ["step 2, runFlow.when.true: `output.missing` was never set, so it reads as undefined"]
    );
}

/// A step of a subflow file has a new number on every pass and stands in one
/// place; another step of the same file is another place.
#[tokio::test]
async fn a_note_in_a_subflow_run_again_is_given_once_for_its_place() {
    let dir = tempfile::tempdir().expect("a directory");
    let when = format!("- runFlow:\n    when:\n      true: ${{output.missing}}\n{TAP}");
    std::fs::write(
        dir.path().join("sub.yaml"),
        format!("appId: com.t.u\n---\n{when}{when}"),
    )
    .expect("write the subflow");
    std::fs::write(
        dir.path().join("fails.yaml"),
        format!("appId: com.t.u\n---\n{when}- tapOn:\n    id: nope\n"),
    )
    .expect("write the subflow");
    let note = |step: u32| {
        format!(
            "step {step}, runFlow.when.true: `output.missing` was never set, so it reads as undefined"
        )
    };

    let app = MockApp::new();
    let report = Adapter::new(&app, dir.path().to_path_buf())
        .run(&parse_inline(
            "appId: com.t.u\n---\n- repeat:\n    times: 5\n    commands:\n      - runFlow: sub.yaml\n",
        ))
        .await
        .expect("the run passes");
    assert_eq!(report.warnings, [note(2), note(3)]);

    let nope = smix_sdk::describe_selector(&smix_sdk::id("nope"));
    let app = MockApp::new().with_tap_failure(&nope, FailureCode::ElementNotFound);
    let printed: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = Arc::clone(&printed);
    Adapter::new(&app, dir.path().to_path_buf())
        .with_warn(move |w| heard.lock().unwrap().push(w.to_string()))
        .run(&parse_inline(
            "appId: com.t.u\n---\n- retry:\n    maxRetries: 2\n    commands:\n      - runFlow: fails.yaml\n",
        ))
        .await
        .expect_err("the tap fails each time");
    assert_eq!(taps(&app), 3, "each attempt reached the tap");
    assert_eq!(*printed.lock().unwrap(), [note(2)]);
}

/// A block says each skip inside it as a warning of its own, which leaves
/// the name to the note.
#[tokio::test]
async fn a_block_skipped_on_every_pass_says_the_name_once() {
    let app = MockApp::new();
    let yaml = "- repeat:\n    times: 5\n    commands:\n      - runFlow:\n          when:\n            true: \"${output.missing}\"\n          commands:\n            - tapOn: x\n";
    let ran = ran(&app, yaml).await;
    let report = ran.result.as_ref().expect("the run passes");
    let skips = report
        .warnings
        .iter()
        .filter(|w| w.starts_with("inside a block: "));
    assert_eq!(skips.count(), 5, "{:?}", report.warnings);
    assert_eq!(notes(&ran), [note("runFlow.when.true", "output.missing")]);
    assert_eq!(taps(&app), 0);
}

/// A misspelt name keeps `!=` true for ever, and the failure that ends the
/// loop is the first thing read of it.
#[tokio::test]
async fn a_repeat_that_never_ends_names_the_name_never_set() {
    let mut walked = 0;
    for condition in [
        "\"${output.stat != 'done'}\"",
        "{ true: \"${output.stat != 'done'}\" }",
    ] {
        let app = MockApp::new();
        let yaml = format!("- repeat:\n    while: {condition}\n{TAP}");
        let f = failure(ran(&app, &yaml).await);
        assert_eq!(taps(&app), 1000, "{condition}");
        assert!(f.message.contains("max iterations"), "{f}");
        assert!(f.message.contains("(`output.stat` was never set)"), "{f}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

/// The assertion judges, so an optional block around it is skipped.
#[tokio::test]
async fn an_assert_true_of_a_name_never_set_skips_an_optional_block() {
    let app = MockApp::new();
    let yaml = "- runFlow:\n    optional: true\n    commands:\n      - assertTrue: ${output.missing}\n- tapOn: x\n";
    let ran = ran(&app, yaml).await;
    assert_eq!(notes(&ran), [note("assertTrue", "output.missing")]);
    let reason = skip_reason(ran.result.as_ref().expect("the run passes"));
    assert!(
        reason.contains("`output.missing` was never set"),
        "{reason}"
    );
    assert_eq!(taps(&app), 1);
}

/// The payload's place is said down to the field.
#[tokio::test]
async fn a_push_says_which_field_named_nothing_set() {
    let app = MockApp::new();
    let ran = ran(
        &app,
        "- sendPush:\n    title: \"${MISSING == 'a'}\"\n    body: b\n",
    )
    .await;
    let said = notes(&ran);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("step 1, sendPush.aps.alert.title: `MISSING`"),
        "{said:?}"
    );
}
