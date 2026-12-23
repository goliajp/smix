use super::*;

#[path = "flow_typing_failures.rs"]
mod failures;
use serde_json::{Value, json};
use smix_runner_wire::typed::{
    ClearedBy, FocusJudged, FocusNotJudged, Held, IdentifiedBy, TypedFacts, TypedRead,
};
use smix_sdk::TypedAsk;

const TARGETED: &str = "- inputText: { id: f, text: abc }\n";
const FOCUS_SENTENCE: &str = "no element held the keyboard focus when the runner looked after the tap, so it was not checked that the focus was in id: f";

fn flow(body: &str) -> smix_adapter_maestro::Flow {
    parse_flow_yaml(&format!("appId: com.t\n---\n{body}")).expect("a flow that parses")
}

fn answers<const N: usize>(answers: [Result<TypedRead, ExpectationFailure>; N]) -> MockApp {
    let app = MockApp::new();
    app.typing_answers.lock().unwrap().extend(answers);
    app
}

fn field(text: &str) -> Held {
    Held::shown(text.chars().count(), false, Some(text.into()))
}

fn facts(after: &str) -> TypedFacts {
    TypedFacts {
        before: Some(field("")),
        after: Some(field(after)),
        typed_chars: 3,
        identified_by: Some(IdentifiedBy::Identifier),
        ..TypedFacts::default()
    }
}

fn differs(read: TypedRead) -> ExpectationFailure {
    let mut failure = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::AssertionFailed),
        message: read.sentence("fill"),
        suggestions: vec![format!(
            "reads: \"{}\"",
            read.after().unwrap().text.as_deref().unwrap()
        )],
        ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
    });
    failure.typed = Some(read);
    failure.typed_verb = Some("fill".into());
    failure
}

fn step_record(dir: &std::path::Path, step: usize, verb: &str) -> Value {
    let path = dir.join(format!("step-{step}-{verb}.json"));
    serde_json::from_slice(&std::fs::read(path).expect("step's debug record")).unwrap()
}

#[tokio::test]
async fn a1_matched_typing_has_a_read_outcome_in_the_step() {
    let app = answers([Ok(TypedRead::matched(facts("abc")))]);
    let debug = tempfile::tempdir().unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
    let report = adapter.run(&flow(TARGETED)).await.unwrap();
    assert_eq!(report.steps.len(), 1);
    assert!(matches!(report.steps[0], RunStepReport::Typed(_)));
    assert_eq!(adapter.step_timings().len(), 1);
    let timing = adapter.step_timings()[0].to_json();
    assert_eq!(timing["verdict"], "ok");
    let debug = step_record(debug.path(), 1, "inputtext");
    assert_eq!(debug["outcome"], "ok");
    for entry in [timing, debug] {
        assert_eq!(entry["readOutcome"], "matched");
        assert_eq!(entry["identifiedBy"], "identifier");
        assert_eq!(entry["before"], json!({"chars": 0, "masked": false}));
        assert_eq!(entry["after"], json!({"chars": 3, "masked": false}));
        assert!(entry.get("read").is_none());
        assert!(entry.get("focusJudged").is_none());
    }
    assert_eq!(app.calls().len(), 1);
}

#[tokio::test]
async fn a2_differs_fails_the_first_step_and_prints_the_read_beside_after() {
    let app = answers([Err(differs(TypedRead::differs(facts("HELLO"))))]);
    let debug = tempfile::tempdir().unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
    let RunError::Sdk(failure) = adapter.run(&flow(TARGETED)).await.unwrap_err() else {
        panic!("expected the SDK failure");
    };
    assert_eq!(adapter.stopped_in_step(), Some(1));
    assert_eq!(failure.code.as_str(), "ASSERTION_FAILED");
    assert_eq!(failure.cause.as_str(), "app");
    assert_eq!(adapter.step_timings().len(), 1);
    assert_eq!(adapter.step_timings()[0].to_json()["verdict"], "failed");
    let record = step_record(debug.path(), 1, "inputtext");
    let typed = &record["outcome"]["failed"]["typed"];
    assert_eq!(typed["readOutcome"], "differs");
    assert_eq!(typed["read"], "HELLO");
    assert_eq!(typed["after"], json!({"chars": 5, "masked": false}));
    assert_eq!(
        app.calls(),
        [
            MockCall::Fill(smix_sdk::id("f"), "abc".into()),
            MockCall::Screenshot
        ]
    );
}

#[tokio::test]
async fn a3_unread_passes_warns_once_and_lists_only_the_two_changing_reads() {
    let app = answers([
        Ok(TypedRead::older_runner()),
        Ok(TypedRead::older_runner()),
        Ok(TypedRead::still_changing(facts("AB"), field("A"))),
    ]);
    let debug = tempfile::tempdir().unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
    let report = adapter
        .run(&flow(concat!(
            "- inputText: { id: f, text: abc }\n",
            "- inputText: { id: f, text: abc }\n",
            "- repeat: { times: 1, commands: [{ inputText: { id: f, text: abc } }] }\n",
        )))
        .await
        .unwrap();
    assert_eq!(report.steps.len(), 3);
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("the runner on this port is older"));
    let timings = adapter.step_timings();
    assert_eq!(timings.len(), 3);
    for (i, timing) in timings[..2].iter().enumerate() {
        let entry = timing.to_json();
        assert_eq!(entry["verdict"], "ok");
        for out in [entry, step_record(debug.path(), i + 1, "inputtext")] {
            assert_eq!(out["readOutcome"], "unread");
            assert!(out.get("lastReads").is_none());
        }
    }
    let repeat = timings[2].to_json();
    assert_eq!(repeat["steps"].as_array().unwrap().len(), 1);
    let entry = &repeat["steps"][0];
    assert_eq!(entry["verdict"], "ok");
    assert_eq!(entry["readOutcome"], "unread");
    assert_eq!(entry["lastReads"], json!(["A", "AB"]));
    assert_eq!(app.calls().len(), 3);
}

fn focus_not_seen(read: TypedRead) -> TypedRead {
    read.with_focus_not_judged(FocusNotJudged::NoFocusSeen, "id: f")
        .with_focus_judged(FocusJudged::NoFocusSeen)
}

#[tokio::test]
async fn a3b_the_focus_note_is_reported_with_each_read_outcome() {
    let unread = TypedRead::unread_for(facts(""), "no_value", "the field gave no value".into());
    let matched = focus_not_seen(TypedRead::matched(facts("abc")));
    let missed = focus_not_seen(TypedRead::differs(facts("HELLO")));
    let app = answers([
        Ok(focus_not_seen(unread)),
        Ok(matched.clone()),
        Ok(matched),
        Err(differs(missed)),
    ]);
    let debug = tempfile::tempdir().unwrap();
    let emitted = std::sync::Arc::new(Mutex::new(Vec::new()));
    let captured = emitted.clone();
    let mut adapter = Adapter::new(&app, fixtures_dir())
        .with_debug_output(debug.path().into())
        .with_warn(move |w| captured.lock().unwrap().push(w.to_string()));
    let RunError::Sdk(failure) = adapter.run(&flow(&TARGETED.repeat(4))).await.unwrap_err() else {
        panic!("expected the SDK failure");
    };
    assert_eq!(*emitted.lock().unwrap(), [FOCUS_SENTENCE]);
    assert!(failure.message.ends_with(&format!(" [{FOCUS_SENTENCE}]")));
    assert_eq!(adapter.step_timings().len(), 4);
    for i in 0..3 {
        let entry = adapter.step_timings()[i].to_json();
        assert_eq!(entry["verdict"], "ok");
        for read in [entry, step_record(debug.path(), i + 1, "inputtext")] {
            assert_eq!(read["focusJudged"], "noFocusSeen");
            if i == 0 {
                assert_eq!(
                    read["why"],
                    format!("{FOCUS_SENTENCE}; the field gave no value")
                );
            }
        }
    }
    let failed = step_record(debug.path(), 4, "inputtext");
    assert_eq!(
        failed["outcome"]["failed"]["typed"]["focusJudged"],
        "noFocusSeen"
    );
    let mut expected = vec![MockCall::Fill(smix_sdk::id("f"), "abc".into()); 4];
    expected.push(MockCall::Screenshot);
    assert_eq!(app.calls(), expected);
}

#[tokio::test]
async fn a_step_s_reading_says_how_its_field_was_emptied() {
    let by_keys = TypedRead::matched(facts("abc")).with_cleared_by(ClearedBy::SelectDelete, true);
    let app = answers([Ok(by_keys), Ok(TypedRead::matched(facts("abc")))]);
    let debug = tempfile::tempdir().unwrap();
    let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
    adapter
        .run(&flow(&TARGETED.repeat(2)))
        .await
        .expect("typed");
    for (i, word) in [(0, Some("select-delete")), (1, None)] {
        let entry = adapter.step_timings()[i].to_json();
        for read in [entry, step_record(debug.path(), i + 1, "inputtext")] {
            assert_eq!(read.get("clearedBy").and_then(|by| by.as_str()), word);
        }
    }
}

#[tokio::test]
async fn a4_each_typing_form_passes_its_expanded_expected_read() {
    let app = MockApp::new();
    let mut adapter = Adapter::new(&app, fixtures_dir())
        .with_env([("P".into(), "password".into()), ("R".into(), "ABC".into())].into());
    let yaml = concat!(
        "- inputText: { id: f, text: abc, reads: ABC }\n",
        "- inputText: { text: abc, reads: ABC }\n",
        "- inputText: { id: f, text: abc, method: setText, reads: \"${R}\" }\n",
        "- inputText: { secret: P, readsSecret: R }\n",
        "- pasteText: { text: a, reads: A }\n",
    );
    adapter.run(&flow(yaml)).await.unwrap();
    let ask = |reads: &str, secret| TypedAsk {
        reads: Some(reads.into()),
        secret,
        ..TypedAsk::default()
    };
    assert_eq!(
        *app.typing_asks.lock().unwrap(),
        [
            ask("ABC", false),
            ask("ABC", false),
            ask("ABC", false),
            ask("ABC", true),
            ask("A", false),
        ]
    );
    assert_eq!(
        app.calls(),
        [
            MockCall::Fill(smix_sdk::id("f"), "abc".into()),
            MockCall::Fill(smix_sdk::focused(), "abc".into()),
            MockCall::SetText(smix_sdk::id("f"), "abc".into()),
            MockCall::Fill(smix_sdk::focused(), "password".into()),
            MockCall::PasteText(Some("a".into())),
        ]
    );
    let error =
        parse_flow_yaml("appId: com.t\n---\n- inputText: { secret: P, reads: ABC }\n").unwrap_err();
    assert!(
        error
            .to_string()
            .contains("the field's reading is a secret too: name its variable with readsSecret"),
        "{error}"
    );
}

#[test]
fn a7_typing_mappings_round_trip_with_their_expected_read() {
    let original = flow(concat!(
        "- inputText: { id: f, text: abc, reads: ABC }\n",
        "- inputText: { text: abc, reads: ABC, method: setText }\n",
        "- inputText: { secret: P, readsSecret: R }\n",
        "- pasteText: { text: a, reads: A }\n",
        "- inputText: { text: abc, reads: 123 }\n",
    ));
    let yaml = smix_adapter_maestro::emit_flow_yaml(&original.steps, &original.app_id).unwrap();
    let parsed = parse_flow_yaml(&yaml).unwrap();
    assert_eq!(parsed.steps.len(), 5);
    assert_eq!(parsed.steps, original.steps);
    assert_eq!(yaml.matches("reads:").count(), 4);
    assert_eq!(yaml.matches("readsSecret:").count(), 1);
}

#[test]
fn a9_typing_refuses_optional_on_the_step_itself() {
    let error =
        parse_flow_yaml("appId: com.t\n---\n- inputText: { id: f, text: a, optional: true }\n")
            .unwrap_err();
    let smix_adapter_maestro::ParseError::InvalidValue { field, reason } = error else {
        panic!("expected a key refusal, got {error}");
    };
    assert_eq!(field, "inputText");
    assert_eq!(
        reason,
        "`optional`: this verb does not carry out `optional`; wrap the step — `runFlow: { optional: true, commands: [ … ] }`"
    );
    assert_eq!(flow("- inputText: { id: f, text: a }\n").steps.len(), 1);
}
