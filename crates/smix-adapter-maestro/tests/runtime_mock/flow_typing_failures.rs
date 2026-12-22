use super::*;

#[tokio::test]
async fn a5_a_secret_differs_by_length_and_a_plain_step_shows_its_read() {
    for (body, text, read, secret) in [
        ("- inputText: { secret: P }\n", "hunter2", "HUNTER2", true),
        ("- inputText: hello\n", "hello", "HELLO", false),
    ] {
        let app = answers([Err(differs(TypedRead::differs(facts(read))))]);
        let debug = tempfile::tempdir().unwrap();
        let mut adapter = Adapter::new(&app, fixtures_dir())
            .with_debug_output(debug.path().into())
            .with_env([("P".into(), "hunter2".into())].into());
        let failure = adapter.run(&flow(body)).await.unwrap_err();
        let out = step_record(debug.path(), 1, "inputtext");
        let typed = &out["outcome"]["failed"]["typed"];
        assert_eq!(typed["readOutcome"], "differs");
        assert_eq!(typed["after"]["chars"], read.chars().count());
        for said in [out.to_string(), failure.to_string()] {
            if secret {
                assert_eq!(said.matches(read).count(), 0);
            } else {
                assert!(said.matches(read).count() >= 1);
            }
            assert_eq!(said.matches("hunter2").count(), 0);
            if !secret {
                assert_eq!(said.matches("***").count(), 0);
            }
        }
        assert_eq!(
            app.calls(),
            [
                MockCall::Fill(smix_sdk::focused(), text.into()),
                MockCall::Screenshot
            ]
        );
    }
}

#[tokio::test]
async fn a6_an_optional_block_keeps_the_read_that_skipped_it() {
    for (block, times, optional, slug) in [
        ("runFlow", "", true, "runflowinline"),
        ("repeat", "    times: 1\n", true, "repeat"),
        ("runFlow", "", false, "runflowinline"),
    ] {
        let app = answers([Err(differs(TypedRead::differs(facts("HELLO"))))]);
        let debug = tempfile::tempdir().unwrap();
        let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
        let yaml = format!(
            "- {block}:\n{times}    optional: {optional}\n    commands:\n      {TARGETED}- pressKey: Enter\n"
        );
        let result = adapter.run(&flow(&yaml)).await;
        if optional {
            let report = result.unwrap();
            assert_eq!(report.steps.len(), 2);
            assert_eq!(adapter.step_timings().len(), 2);
            let entry = adapter.step_timings()[0].to_json();
            assert_eq!(entry["verdict"], "skipped");
            assert_eq!(entry["steps"].as_array().unwrap().len(), 1);
            assert_eq!(entry["steps"][0]["verdict"], "failed");
            let record = step_record(debug.path(), 1, slug);
            assert!(entry["reason"].as_str().unwrap().contains("HELLO"));
            assert!(
                record["outcome"]["skipped"]
                    .as_str()
                    .unwrap()
                    .contains("HELLO")
            );
            for said in [entry, record] {
                assert_eq!(said["readOutcome"], "differs");
                assert_eq!(said["read"], "HELLO");
                assert_eq!(said["before"], json!({"chars": 0, "masked": false}));
                assert_eq!(said["after"], json!({"chars": 5, "masked": false}));
            }
            assert_eq!(
                app.calls(),
                [
                    MockCall::Fill(smix_sdk::id("f"), "abc".into()),
                    MockCall::PressKey(KeyName::Return)
                ]
            );
        } else {
            let RunError::Sdk(failure) = result.unwrap_err() else {
                panic!("expected SDK failure")
            };
            assert_eq!(failure.code, FailureCode::AssertionFailed);
            assert_eq!(adapter.stopped_in_step(), Some(1));
            assert_eq!(
                app.calls(),
                [
                    MockCall::Fill(smix_sdk::id("f"), "abc".into()),
                    MockCall::Screenshot
                ]
            );
        }
    }
}

#[tokio::test]
async fn a8_paste_that_differs_fails() {
    let app = answers([Err(differs(TypedRead::differs(facts("HELLO"))))]);
    let mut adapter = Adapter::new(&app, fixtures_dir());
    let RunError::Sdk(failure) = adapter
        .run(&flow("- pasteText: { text: hello, reads: Hello }\n"))
        .await
        .unwrap_err()
    else {
        panic!("expected the SDK failure");
    };
    assert_eq!(failure.code, FailureCode::AssertionFailed);
    assert_eq!(adapter.stopped_in_step(), Some(1));
    assert_eq!(app.calls(), [MockCall::PasteText(Some("hello".into()))]);
}

#[tokio::test]
async fn a4_a_masked_field_makes_both_texts_secret_for_later_steps() {
    let mut app = MockApp::new();
    app.typing_masks = true;
    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter
        .run(&flow(concat!(
            "- inputText: { id: f, text: password, reads: PASSWORD }\n",
            "- inputText: { text: a, reads: password }\n",
            "- inputText: PASSWORD\n",
        )))
        .await
        .unwrap();
    let asks = app.typing_asks.lock().unwrap();
    assert_eq!(asks.len(), 3);
    assert_eq!(
        asks[0],
        TypedAsk {
            reads: Some("PASSWORD".into()),
            secret: false,
            ..TypedAsk::default()
        }
    );
    assert_eq!(
        asks[1],
        TypedAsk {
            reads: Some("password".into()),
            secret: true,
            ..TypedAsk::default()
        }
    );
    assert_eq!(
        asks[2],
        TypedAsk {
            reads: None,
            secret: true,
            ..TypedAsk::default()
        }
    );
}

#[tokio::test]
async fn a_failed_clear_reports_what_remained_only_when_read() {
    for (remains, after, read) in [
        (
            Some(field("old")),
            json!({"chars": 3, "masked": false}),
            Some(json!("old")),
        ),
        (None, Value::Null, None),
    ] {
        let readback = TypedRead::not_empty(
            TypedFacts {
                before: Some(field("old value")),
                ..TypedFacts::default()
            },
            remains,
            2,
        );
        let mut failure = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::AssertionFailed),
            message: readback.sentence("fill"),
            ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
        });
        failure.typed = Some(readback);
        let app = answers([Err(failure)]);
        let debug = tempfile::tempdir().unwrap();
        let mut adapter = Adapter::new(&app, fixtures_dir()).with_debug_output(debug.path().into());
        adapter.run(&flow(TARGETED)).await.unwrap_err();
        let record = step_record(debug.path(), 1, "inputtext");
        let typed = &record["outcome"]["failed"]["typed"];
        assert_eq!(typed["readOutcome"], "unread");
        assert_eq!(typed["before"], json!({"chars": 9, "masked": false}));
        assert_eq!(typed["after"], after);
        assert_eq!(typed.get("read"), read.as_ref());
        assert_eq!(
            app.calls(),
            [
                MockCall::Fill(smix_sdk::id("f"), "abc".into()),
                MockCall::Screenshot
            ]
        );
    }
}

#[tokio::test]
async fn a5_a_later_successful_read_redacts_earlier_secrets() {
    const PREVIOUS: &str = "hunter2x";
    const AFTER: &str = "HUNTER2xy";
    for (first, secret) in [
        ("- inputText: { secret: P }\n", true),
        ("- inputText: hunter2\n", false),
    ] {
        let app = answers([
            Ok(TypedRead::matched(facts("hunter2"))),
            Ok(TypedRead::still_changing(facts(AFTER), field(PREVIOUS))),
        ]);
        let debug = tempfile::tempdir().unwrap();
        let mut adapter = Adapter::new(&app, fixtures_dir())
            .with_debug_output(debug.path().into())
            .with_env([("P".into(), "hunter2".into())].into());
        let report = adapter
            .run(&flow(&format!("{first}- inputText: x\n")))
            .await
            .expect("both typing steps pass");
        assert_eq!(report.steps.len(), 2);
        assert_eq!(
            app.calls(),
            [
                MockCall::Fill(smix_sdk::focused(), "hunter2".into()),
                MockCall::Fill(smix_sdk::focused(), "x".into()),
            ]
        );
        let asks = app.typing_asks.lock().unwrap();
        assert_eq!(asks.len(), 2);
        assert_eq!(asks[0].secret, secret);
        assert_eq!(asks[1], TypedAsk::default());

        let timings = adapter.step_timings();
        assert_eq!(timings.len(), 2);
        let timing = timings[1].to_json();
        let record = step_record(debug.path(), 2, "inputtext");
        for entry in [&timing, &record] {
            assert_eq!(entry["readOutcome"], "unread");
            assert_eq!(
                entry["after"],
                json!({"chars": AFTER.len(), "masked": false})
            );
            let why = entry["why"].as_str().unwrap();
            if secret {
                assert_eq!(
                    entry["lastReads"],
                    json!([{"chars": PREVIOUS.len()}, {"chars": AFTER.len()}])
                );
                assert!(
                    why.contains("it read 8 characters and then 9 characters"),
                    "{why}"
                );
            } else {
                assert_eq!(entry["lastReads"], json!([PREVIOUS, AFTER]));
                assert!(why.contains(PREVIOUS) && why.contains(AFTER), "{why}");
            }
        }
        if secret {
            for output in [timing.to_string(), record.to_string()] {
                assert_eq!(
                    output.to_ascii_lowercase().matches("hunter2").count(),
                    0,
                    "{output}"
                );
            }
        }
    }
}

#[tokio::test]
async fn a7_a_field_that_took_no_focus_names_the_run_s_flag_on_ios_only() {
    let mut walked = 0;
    for (platform, hint) in [
        (
            smix_driver::Platform::Ios,
            "Look again. If the accessibility tree cannot report this field's focus (a React Native \
             hidden input is the usual case), give this step `forceKeyEvents: true`, or run with --force-key-events: the keys are then sent even where the focus is not seen in the field, so they can go \
             to another field and old text may remain.",
        ),
        (smix_driver::Platform::Android, "Look again."),
    ] {
        let mut refused = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "id: f was tapped and did not take keyboard focus".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        });
        refused.hint_key_events("Look again.", "use `with_force_key_events(true)`");
        let app = answers([Err(refused)]).with_platform(platform);
        let mut adapter = Adapter::new(&app, fixtures_dir());
        let RunError::Sdk(failure) = adapter.run(&flow(TARGETED)).await.unwrap_err() else {
            panic!("expected the SDK failure");
        };
        assert_eq!(failure.hint.as_deref(), Some(hint), "{platform:?}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

/// The SDK masks a declared secret before a flow sees the failure; the
/// hint is still the run's own, with the secret masked in it.
#[tokio::test]
async fn a8_the_run_s_flag_is_named_whatever_secret_was_typed() {
    let mut walked = 0;
    for (secret, named) in [
        ("hello", "run with --force-key-events: "),
        ("with", "run *** --force-key-events: "),
        ("force", "run with --***-key-events: "),
        ("events", "run with --force-key-***: "),
    ] {
        let mut refused = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "id: f was tapped and did not take keyboard focus".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        });
        refused.hint_key_events("Look again.", "use `with_force_key_events(true)`");
        let app = answers([Err(refused.without_secret(secret))]);
        let mut adapter =
            Adapter::new(&app, fixtures_dir()).with_env([("P".into(), secret.to_string())].into());
        let step = "- inputText: { id: f, secret: P }\n";
        let RunError::Sdk(failure) = adapter.run(&flow(step)).await.unwrap_err() else {
            panic!("expected the SDK failure");
        };
        let hint = failure.hint.expect("a hint");
        assert_eq!(hint.matches(named).count(), 1, "{secret}: {hint}");
        assert_eq!(hint.matches("(true)").count(), 0, "{hint}");
        walked += 1;
    }
    assert_eq!(walked, 4);
}

/// The hints a typing step fails with when the focus was not seen: in the
/// field it tapped, and for a step that names no field.
fn refused_for_the_focus() -> [ExpectationFailure; 2] {
    let refused = || {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "no focus".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        })
    };
    let mut tapped = refused();
    tapped.hint_key_events("Look again.", "use `with_force_key_events(true)`");
    [tapped, smix_sdk::focused_fill_refusal(refused())]
}

/// For each step, how often its two hints name the step's key and the run's
/// flag.
async fn assert_named(steps: &[&str], key: usize, flag: usize) {
    let mut walked = 0;
    for step in steps {
        for refused in refused_for_the_focus() {
            let app = answers([Err(refused)]).with_platform(smix_driver::Platform::Ios);
            let mut adapter = Adapter::new(&app, fixtures_dir())
                .with_env([("P".into(), "hunter2".into())].into());
            let RunError::Sdk(failure) = adapter.run(&flow(step)).await.unwrap_err() else {
                panic!("expected the SDK failure");
            };
            let hint = failure.hint.expect("a hint");
            let said = |word: &str| hint.matches(word).count();
            assert_eq!(said("forceKeyEvents"), key, "{step}{hint}");
            assert_eq!(said("--force-key-events"), flag, "{step}{hint}");
            assert_eq!(said("with_force_key_events"), 0, "{step}{hint}");
            assert_eq!(said("Look again.") + said("Name the field"), 1, "{hint}");
            walked += 1;
        }
    }
    assert_eq!(walked, 2 * steps.len());
}

#[tokio::test]
async fn a9_a_step_that_can_take_the_key_is_told_of_it() {
    let steps = [
        "- inputText: hi\n",
        "- inputText: { id: f, text: hi }\n",
        "- inputText: { secret: P }\n",
        "- pasteText: hi\n",
    ];
    assert_named(&steps, 1, 1).await;
}

#[tokio::test]
async fn a10_a_paste_of_the_clipboard_has_no_key_and_is_told_of_the_flag_only() {
    assert_named(&["- pasteText\n"], 0, 1).await;
}

#[tokio::test]
async fn a11_a_step_that_sets_or_forces_already_is_told_of_neither() {
    let steps = [
        "- inputText: { id: f, text: hi, method: setText }\n",
        "- inputText: { secret: P, method: setText }\n",
        "- inputText: { text: hi, forceKeyEvents: true }\n",
        "- inputText: { id: f, secret: P, forceKeyEvents: true }\n",
        "- pasteText: { text: hi, forceKeyEvents: true }\n",
    ];
    assert_named(&steps, 0, 0).await;
}
