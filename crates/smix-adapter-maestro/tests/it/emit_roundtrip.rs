//! `emit_flow_yaml` is the inverse of `parse_flow_yaml` for the
//! round-trip core set: a `Vec<Step>` emitted to maestro yaml must parse
//! back to the exact same `Vec<Step>` (step-level equality). Variants and
//! selector shapes outside the core set are refused explicitly rather
//! than silently mis-emitted.

use smix_adapter_maestro::{EmitError, Step, emit_flow_yaml, parse_flow_yaml};
use smix_selector::{Modifiers, Pattern, Selector, True};

fn id(s: &str) -> Selector {
    Selector::Id {
        id: s.to_string(),
        modifiers: Modifiers::default(),
    }
}

fn text(s: &str) -> Selector {
    Selector::Text {
        text: Pattern::Text(s.to_string()),
        modifiers: Modifiers::default(),
    }
}

fn label(s: &str) -> Selector {
    Selector::Label {
        label: s.to_string(),
        modifiers: Modifiers::default(),
    }
}

fn launch(app_id: &str) -> Step {
    Step::LaunchApp(smix_adapter_maestro::LaunchAppArgs {
        app_id: app_id.to_string(),
        clear_state: false,
        clear_keychain: false,
        permissions: Vec::new(),
        arguments: Vec::new(),
        stop_app: true,
        wait_for_interactive_ms: None,
        front: None,
    })
}

#[test]
fn emit_core_steps_round_trip() {
    let steps = vec![
        launch("com.x"),
        Step::TapOn(smix_adapter_maestro::TapOnArgs {
            selector: id("submit-btn"),
            optional: false,
            dispatch: None,
            timeout_ms: None,
        }),
        Step::TapOn(smix_adapter_maestro::TapOnArgs {
            selector: text("Login"),
            optional: false,
            dispatch: None,
            timeout_ms: None,
        }),
        Step::TapOn(smix_adapter_maestro::TapOnArgs {
            selector: label("Settings"),
            optional: false,
            dispatch: None,
            timeout_ms: None,
        }),
        Step::InputTextInto(smix_adapter_maestro::InputTextIntoArgs {
            selector: id("email"),
            text: "a@b.com".to_string(),
            reads: None,
            force_key_events: false,
        }),
        Step::InputText("hello world".to_string()),
        Step::AssertVisible(smix_adapter_maestro::AssertVisibleArgs {
            selector: text("Welcome"),
        }),
        Step::AssertVisible(smix_adapter_maestro::AssertVisibleArgs {
            selector: id("hero"),
        }),
        Step::AssertNotVisible(smix_adapter_maestro::AssertNotVisibleArgs {
            selector: text("Error"),
        }),
        Step::Optional(Box::new(Step::AssertVisible(
            smix_adapter_maestro::AssertVisibleArgs {
                selector: text("Maybe"),
            },
        ))),
        Step::Optional(Box::new(Step::AssertNotVisible(
            smix_adapter_maestro::AssertNotVisibleArgs {
                selector: id("spinner"),
            },
        ))),
        Step::ExtendedWaitUntil(smix_adapter_maestro::ExtendedWaitUntilArgs {
            selector: id("spinner"),
            timeout_ms: 5000,
            expect_visible: true,
        }),
        Step::ExtendedWaitUntil(smix_adapter_maestro::ExtendedWaitUntilArgs {
            selector: id("spinner"),
            timeout_ms: 3000,
            expect_visible: false,
        }),
        Step::WaitForAnimationToEnd(smix_adapter_maestro::WaitForAnimationToEndArgs {
            ceiling_ms: 400,
        }),
        Step::Back(Default::default()),
        Step::Back(smix_adapter_maestro::BlockOptions {
            label: Some("close the detail".into()),
            optional: true,
        }),
        Step::PressKey(smix_sdk::KeyName::Return),
        Step::EraseText(10),
        Step::Swipe(smix_adapter_maestro::SwipeArgs {
            from: (0.5, 0.7),
            to: (0.5, 0.3),
        }),
        Step::ScrollUntilVisible(smix_adapter_maestro::ScrollUntilVisibleArgs {
            selector: id("target"),
            direction: "down".to_string(),
            until: smix_driver::ScrollUntil::default(),
            opts: smix_adapter_maestro::BlockOptions::default(),
        }),
        // Every key the verb reads, away from its default, so a key the
        // emitter forgets comes back as the default and fails the compare.
        Step::ScrollUntilVisible(smix_adapter_maestro::ScrollUntilVisibleArgs {
            selector: id("row"),
            direction: "up".to_string(),
            until: smix_driver::ScrollUntil {
                reach: smix_driver::Reach {
                    visibility: 0.5,
                    center_element: true,
                },
                timeout: std::time::Duration::from_millis(3000),
            },
            opts: smix_adapter_maestro::BlockOptions {
                label: Some("find the row".into()),
                optional: true,
            },
        }),
        Step::StopApp,
        Step::HideKeyboard,
        Step::Scroll,
    ];

    let yaml = emit_flow_yaml(&steps, "com.x").expect("core steps emit");
    let flow =
        parse_flow_yaml(&yaml).unwrap_or_else(|e| panic!("emitted yaml must parse: {e}\n{yaml}"));
    assert_eq!(flow.steps, steps, "round-trip must be faithful\n{yaml}");
}

#[test]
fn emit_refuses_out_of_core_variant() {
    let steps = vec![Step::AssertCondition(
        smix_adapter_maestro::AssertConditionArgs {
            condition: "the banner is red".to_string(),
        },
    )];
    let err = emit_flow_yaml(&steps, "com.x").expect_err("out-of-core variant refused");
    assert!(matches!(err, EmitError::Unsupported { .. }), "got {err:?}");
}

#[test]
fn emit_refuses_unsupported_selector() {
    let steps = vec![Step::TapOn(smix_adapter_maestro::TapOnArgs {
        selector: Selector::Focused {
            focused: True(true),
        },
        optional: false,
        dispatch: None,
        timeout_ms: None,
    })];
    let err = emit_flow_yaml(&steps, "com.x").expect_err("focused selector refused");
    assert!(matches!(err, EmitError::Unsupported { .. }), "got {err:?}");
}

/// The two bounds verbs come back as they went out, `within` included,
/// and an exact comparison is written without a `within` at all.
#[test]
fn bounds_verbs_round_trip() {
    let steps = vec![
        launch("com.x"),
        Step::RememberBounds(smix_adapter_maestro::RememberBoundsArgs {
            selector: id("btn-stop"),
            name: "stop".into(),
        }),
        Step::AssertBoundsUnchanged(smix_adapter_maestro::AssertBoundsUnchangedArgs {
            selector: id("btn-stop"),
            was: "stop".into(),
            within_dp: 0.0,
        }),
        Step::AssertBoundsUnchanged(smix_adapter_maestro::AssertBoundsUnchangedArgs {
            selector: text("Stop"),
            was: "stop".into(),
            within_dp: 1.5,
        }),
    ];
    let yaml = emit_flow_yaml(&steps, "com.x").expect("bounds verbs emit");
    let flow =
        parse_flow_yaml(&yaml).unwrap_or_else(|e| panic!("emitted yaml must parse: {e}\n{yaml}"));
    assert_eq!(flow.steps, steps, "round-trip must be faithful\n{yaml}");
}

/// `stays` over each condition and both spans, and `extendedWaitUntil`
/// over `shown`, come back as they went out.
#[test]
fn stays_and_a_shown_wait_round_trip() {
    use smix_adapter_maestro::{Condition, Shown, ShownBound, Span};
    let shown = |bound| Shown {
        selector: id("fab"),
        bound,
    };
    let steps = vec![
        launch("com.x"),
        Step::Stays(smix_adapter_maestro::StaysArgs {
            condition: Condition::Shown(shown(ShownBound::AtLeast(0.9))),
            span: Span::For(3500),
            opts: smix_adapter_maestro::BlockOptions::default(),
        }),
        Step::ExtendedWaitUntilShown(smix_adapter_maestro::ExtendedWaitUntilShownArgs {
            shown: shown(ShownBound::Below(0.7)),
            timeout_ms: 1500,
        }),
        Step::Stays(smix_adapter_maestro::StaysArgs {
            condition: Condition::Visible(id("fab")),
            span: Span::During(vec![Step::TapOn(smix_adapter_maestro::TapOnArgs {
                selector: id("row"),
                optional: false,
                dispatch: None,
                timeout_ms: None,
            })]),
            opts: smix_adapter_maestro::BlockOptions {
                label: Some("held".into()),
                optional: true,
            },
        }),
        Step::Stays(smix_adapter_maestro::StaysArgs {
            condition: Condition::NotVisible(text("Loading")),
            span: Span::For(500),
            opts: smix_adapter_maestro::BlockOptions::default(),
        }),
    ];
    let yaml = emit_flow_yaml(&steps, "com.x").expect("stays emits");
    let flow =
        parse_flow_yaml(&yaml).unwrap_or_else(|e| panic!("emitted yaml must parse: {e}\n{yaml}"));
    assert_eq!(flow.steps, steps, "round-trip must be faithful\n{yaml}");
}

/// A watch comes back with its selector, its inner steps and its
/// `optional`, and a default watch writes no `optional` at all.
#[test]
fn never_visible_round_trips() {
    let steps = vec![
        launch("com.x"),
        Step::NeverVisible(smix_adapter_maestro::NeverVisibleArgs {
            selector: id("loading-overlay"),
            during: vec![
                Step::TapOn(smix_adapter_maestro::TapOnArgs {
                    selector: id("row-alert-1"),
                    optional: false,
                    dispatch: None,
                    timeout_ms: None,
                }),
                Step::AssertVisible(smix_adapter_maestro::AssertVisibleArgs {
                    selector: id("player-surface"),
                }),
            ],
            opts: smix_adapter_maestro::BlockOptions::default(),
        }),
        Step::NeverVisible(smix_adapter_maestro::NeverVisibleArgs {
            selector: text("Loading"),
            during: vec![Step::TapOn(smix_adapter_maestro::TapOnArgs {
                selector: id("go"),
                optional: false,
                dispatch: None,
                timeout_ms: None,
            })],
            opts: smix_adapter_maestro::BlockOptions {
                label: None,
                optional: true,
            },
        }),
    ];
    let yaml = emit_flow_yaml(&steps, "com.x").expect("neverVisible emits");
    let flow =
        parse_flow_yaml(&yaml).unwrap_or_else(|e| panic!("emitted yaml must parse: {e}\n{yaml}"));
    assert_eq!(flow.steps, steps, "round-trip must be faithful\n{yaml}");
}

/// `SetText` has no maestro yaml form of its own: emitting it as anything
/// would write a flow that does something else, so it is refused by name.
#[test]
fn emit_refuses_set_text_by_name() {
    let steps = vec![Step::SetText(smix_adapter_maestro::SetTextArgs {
        selector: Some(id("field")),
        text: "x".to_string(),
        reads: None,
    })];
    let err = emit_flow_yaml(&steps, "com.x").expect_err("setText refused");
    assert!(
        matches!(err, EmitError::Unsupported { verb: "inputText" }),
        "got {err:?}"
    );
}

/// A launch step that does not say `stopApp` stops the app first, as
/// maestro does: the default is what a missing key reads as.
#[test]
fn a_launch_that_does_not_say_stop_app_stops_it() {
    let mut value = serde_json::to_value(launch("com.x")).unwrap();
    let fields = value
        .as_object_mut()
        .and_then(|o| o.values_mut().next())
        .and_then(|v| v.as_object_mut())
        .expect("launchApp serialises as a map of fields");
    let key = fields
        .keys()
        .find(|k| k.to_ascii_lowercase().replace('_', "") == "stopapp")
        .cloned()
        .expect("the stop flag is serialised");
    fields.remove(&key);
    let step: Step = serde_json::from_value(value).unwrap();
    assert!(
        matches!(
            step,
            Step::LaunchApp(smix_adapter_maestro::LaunchAppArgs { stop_app: true, .. })
        ),
        "got {step:?}"
    );
}

/// `front:` names the app expected in front after a launch: it is read
/// beside an `appId` taken from the flow's header and beside
/// `stopApp: false`, and is written back as it was read.
#[test]
fn the_app_named_in_front_round_trips() {
    let yaml = "appId: com.x\n---\n- launchApp: { front: com.y }\n\
                - launchApp: { appId: com.z, stopApp: false, front: com.y }\n- launchApp\n";
    let flow = parse_flow_yaml(yaml).expect("the flow parses");
    let read: Vec<_> = flow
        .steps
        .iter()
        .map(|step| match step {
            Step::LaunchApp(args) => (args.app_id.as_str(), args.stop_app, args.front.as_deref()),
            other => panic!("not a launch: {other:?}"),
        })
        .collect();
    assert_eq!(
        read,
        [
            ("com.x", true, Some("com.y")),
            ("com.z", false, Some("com.y")),
            ("com.x", true, None),
        ]
    );
    let emitted = emit_flow_yaml(&flow.steps, "com.x").expect("the launches emit");
    let again = parse_flow_yaml(&emitted).expect("the emitted flow parses");
    assert_eq!(again.steps, flow.steps, "{emitted}");
    assert_eq!(emitted.matches("front: com.y").count(), 2, "{emitted}");
}
