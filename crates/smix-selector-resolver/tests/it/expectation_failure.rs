//! Unit tests for smix-error.

use smix_error::{FailureCode, edit_distance, similarity};
use smix_runner_wire::typed::{FocusRefusal, FocusedSaid};
use smix_screen::{ElementSummary, Rect, Role};
use smix_selector::{Modifiers, Pattern, Selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, build_suggestions};

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn summary(role: Option<Role>, name: Option<&str>, id: Option<&str>) -> ElementSummary {
    ElementSummary {
        role,
        name: name.map(String::from),
        id: id.map(String::from),
        text: None,
        bounds: rect(0.0, 0.0, 10.0, 10.0),
        enabled: true,
    }
}

// ---- FailureCode wire ---------------------------------------------------

#[test]
fn failure_code_serde_screaming_snake_case() {
    let codes = [
        (FailureCode::ElementNotFound, "\"ELEMENT_NOT_FOUND\""),
        (FailureCode::NotVisible, "\"NOT_VISIBLE\""),
        (FailureCode::NotEnabled, "\"NOT_ENABLED\""),
        (FailureCode::Ambiguous, "\"AMBIGUOUS\""),
        (FailureCode::Timeout, "\"TIMEOUT\""),
        (FailureCode::AssertionFailed, "\"ASSERTION_FAILED\""),
        (FailureCode::AppNotRunning, "\"APP_NOT_RUNNING\""),
        (FailureCode::AppNotInForeground, "\"APP_NOT_IN_FOREGROUND\""),
        (FailureCode::SimulatorNotBooted, "\"SIMULATOR_NOT_BOOTED\""),
        (FailureCode::DriverError, "\"DRIVER_ERROR\""),
        (FailureCode::ScreenNotRead, "\"SCREEN_NOT_READ\""),
    ];
    for (c, expected) in codes {
        let json = serde_json::to_string(&c).expect("serialize");
        assert_eq!(json, expected);
        let parsed: FailureCode = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, c);
    }
}

// ---- ExpectationFailure shape ------------------------------------------

#[test]
fn expectation_failure_basic_construct() {
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "element not found".into(),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    });
    assert_eq!(f.code, FailureCode::ElementNotFound);
    assert_eq!(f.message, "element not found");
    assert!(f.selector.is_none());
    assert!(f.suggestions.is_empty());
    assert!(f.visible_elements.is_empty());
}

#[test]
fn a_failure_says_whose_it_is_and_one_without_the_word_is_not_read() {
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: "m".into(),
        ..FailureInit::caused_by(smix_error::Cause::Host)
    });
    let mut said = serde_json::to_value(&f).expect("serializes");
    assert_eq!(said["cause"], "host", "{said}");
    let back: ExpectationFailure = serde_json::from_value(said.clone()).expect("reads back");
    assert_eq!(back.cause, smix_error::Cause::Host);
    said.as_object_mut()
        .expect("an object")
        .remove("cause")
        .expect("the key was there");
    let without = serde_json::from_value::<ExpectationFailure>(said).expect_err("no default");
    assert!(without.to_string().contains("cause"), "{without}");
}

#[test]
fn expectation_failure_serde_round_trip_camel_case() {
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::NotVisible),
        message: "hidden".into(),
        selector: Some(Selector::Text {
            text: Pattern::text("Submit"),
            modifiers: Modifiers::default(),
        }),
        suggestions: vec!["Did you mean 'Submit'?".into()],
        visible_elements: vec![summary(Some(Role::Button), Some("OK"), Some("btn-ok"))],
        hint: Some("button is offscreen".into()),
        device_log: vec!["[stderr] foo".into()],
        ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
    });
    let json = serde_json::to_string(&f).expect("serialize");
    assert!(json.contains("\"ok\":false"));
    assert!(json.contains("\"code\":\"NOT_VISIBLE\""));
    assert!(json.contains("\"visibleElements\""));
    assert!(json.contains("\"deviceLog\""));
    let parsed: ExpectationFailure = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(parsed.code, FailureCode::NotVisible);
    assert_eq!(parsed.suggestions.len(), 1);
    assert_eq!(parsed.visible_elements.len(), 1);
}

#[test]
fn expectation_failure_skip_empty_optionals() {
    // Empty suggestions / visible_elements / device_log default-serialize
    // to empty arrays (wire contract: present-but-empty). hint / selector /
    // screenshot use skip_serializing_if so they're absent when None.
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::Timeout),
        message: "tap timed out".into(),
        ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
    });
    let json = serde_json::to_string(&f).expect("serialize");
    assert!(!json.contains("\"hint\""));
    assert!(!json.contains("\"selector\""));
    assert!(!json.contains("\"screenshot\""));
    assert!(!json.contains("\"deviceLog\""));
}

#[test]
fn what_held_the_focus_travels_in_the_json_and_stays_out_when_there_is_none() {
    let mut f = ExpectationFailure::new(FailureInit::caused_by(
        FailureCode::ElementNotFound.usual_cause(),
    ));
    let without = serde_json::to_value(&f).expect("serialize");
    assert!(
        !without
            .as_object()
            .expect("an object")
            .contains_key("focus")
    );
    let back: ExpectationFailure = serde_json::from_value(without).expect("reads back");
    assert_eq!(back.focus, None);
    f.focus = Some(FocusRefusal {
        tapped_seen: false,
        focused: Some(FocusedSaid {
            identifier: Some("other".into()),
            r#type: Some("textField".into()),
            frame: Some([10.0, 20.0, 100.0, 50.0]),
        }),
        waited_ms: Some(6000),
    });
    let with = serde_json::to_value(&f).expect("serialize");
    assert_eq!(
        with["focus"],
        serde_json::json!({"tappedSeen": false, "waitedMs": 6000,
            "focused": {"identifier": "other", "type": "textField", "frame": [10.0, 20.0, 100.0, 50.0]}})
    );
    let back: ExpectationFailure = serde_json::from_value(with).expect("reads back");
    assert_eq!(back.focus, f.focus);
}

// ---- to_prompt rendering ------------------------------------------------

#[test]
fn to_prompt_basic_shape() {
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "element not found: { text: \"Login\" }".into(),
        selector: Some(Selector::Text {
            text: Pattern::text("Login"),
            modifiers: Modifiers::default(),
        }),
        suggestions: vec!["Did you mean \"Log in\"?".into()],
        visible_elements: vec![
            summary(Some(Role::Button), Some("Log in"), Some("btn-login")),
            summary(Some(Role::Cell), Some("Dashboard"), None),
        ],
        hint: Some("selector text is case-insensitive — check label".into()),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    });
    let prompt = f.to_prompt();
    assert!(prompt.starts_with("FAIL [ELEMENT_NOT_FOUND]:"));
    assert!(prompt.contains("selector:"));
    assert!(prompt.contains("suggestions:"));
    assert!(prompt.contains("Did you mean"));
    assert!(prompt.contains("visible elements"));
    assert!(prompt.contains("button "));
    assert!(prompt.contains("hint:"));
}

#[test]
fn to_prompt_lists_ten_in_full_and_the_rest_by_their_words() {
    let visibles: Vec<ElementSummary> = (0..15)
        .map(|i| summary(Some(Role::Cell), Some(&format!("Cell-{}", i)), None))
        .collect();
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "x".into(),
        visible_elements: visibles,
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    });
    let prompt = f.to_prompt();
    // ten described in full, one line each
    assert!(prompt.contains("(top 10):"));
    assert!(prompt.contains("- cell name=\"Cell-9\""), "{prompt}");
    assert!(!prompt.contains("- cell name=\"Cell-10\""), "{prompt}");
    // and every word on the screen after them, on one line
    assert!(
        prompt.contains("the rest of the screen's text: \"Cell-10\", \"Cell-11\""),
        "{prompt}"
    );
    assert!(prompt.contains("\"Cell-14\""), "{prompt}");
}

#[test]
fn to_prompt_device_log_caps_at_last_200_lines() {
    let logs: Vec<String> = (0..300).map(|i| format!("line {}", i)).collect();
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: "x".into(),
        device_log: logs,
        ..FailureInit::caused_by(FailureCode::DriverError.usual_cause())
    });
    let prompt = f.to_prompt();
    // Last 200 lines kept; line 99 dropped, line 100 kept.
    assert!(prompt.contains("(last 300 lines):"));
    assert!(!prompt.contains("- line 99\n"));
    assert!(prompt.contains("- line 100"));
    assert!(prompt.contains("- line 299"));
}

#[test]
fn expectation_failure_impl_error_trait() {
    let f = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "x".into(),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    });
    let _err_obj: Box<dyn std::error::Error> = Box::new(f);
}

// ---- edit_distance / similarity ----------------------------------------

#[test]
fn edit_distance_basic() {
    assert_eq!(edit_distance("", ""), 0);
    assert_eq!(edit_distance("abc", ""), 3);
    assert_eq!(edit_distance("", "abc"), 3);
    assert_eq!(edit_distance("abc", "abc"), 0);
    assert_eq!(edit_distance("abc", "abd"), 1);
    assert_eq!(edit_distance("kitten", "sitting"), 3);
    assert_eq!(edit_distance("flaw", "lawn"), 2);
}

#[test]
fn similarity_basic() {
    assert_eq!(similarity("", ""), 1.0);
    assert_eq!(similarity("abc", "abc"), 1.0);
    let s = similarity("kitten", "sitting");
    // (7 - 3) / 7 = 0.571
    assert!((s - 4.0 / 7.0).abs() < 1e-9);
}

// ---- build_suggestions ------------------------------------------------------

#[test]
fn build_suggestions_target_none_returns_empty() {
    let visible = vec![summary(Some(Role::Button), Some("OK"), None)];
    assert!(build_suggestions(None, &visible).is_empty());
}

#[test]
fn build_suggestions_top_3_ordered_by_score_desc_then_field_then_index() {
    let visible = vec![
        summary(Some(Role::Button), Some("Submit"), None),
        summary(Some(Role::Button), Some("Login"), None),
        summary(Some(Role::Button), Some("Cancel"), None),
        summary(Some(Role::Cell), Some("Logout"), None),
    ];
    let s = build_suggestions(Some("Logn"), &visible);
    // Top match should be "Login" (closest), other relevant by score.
    assert!(s.len() <= 3);
    assert!(s[0].contains("Login"));
}

#[test]
fn build_suggestions_matches_id_field() {
    // An id-selector typo is the most common failure: the visible element
    // carries the correct id, differing by one character. build_suggestions
    // must surface it via the `id` field, not only name / text.
    let visible = vec![
        summary(Some(Role::Button), None, Some("search_action_bar")),
        summary(
            Some(Role::Button),
            Some("Settings"),
            Some("settings_homepage_container"),
        ),
    ];
    let s = build_suggestions(Some("search_action_barX"), &visible);
    assert!(!s.is_empty(), "an id typo should yield a suggestion");
    assert!(
        s[0].contains("search_action_bar"),
        "suggestion names the correct id: {s:?}"
    );
    assert!(
        s[0].contains("field id"),
        "suggestion attributes the id field: {s:?}"
    );
}

#[test]
fn build_suggestions_below_threshold_skipped() {
    let visible = vec![summary(
        Some(Role::Button),
        Some("CompletelyDifferent"),
        None,
    )];
    let s = build_suggestions(Some("xyz"), &visible);
    assert!(s.is_empty()); // similarity << 0.5
}

// ---- whose screen a failure happened on ---------------------------------

fn facts_like_a_consumers_android_failure() -> smix_screen::ScreenFacts {
    use smix_screen::{ScreenFacts, WindowInfo, WindowKind};
    ScreenFacts {
        elements: (0..10)
            .map(|i| summary(Some(Role::Button), None, Some(&format!("app_row_{i}"))))
            .collect(),
        total: 30,
        windows: vec![
            WindowInfo {
                package: Some("dev.smix.fixture".into()),
                kind: WindowKind::Application,
                focused: true,
                layer: None,
                touchable: None,
                touchable_rects: Vec::new(),
            },
            WindowInfo {
                package: Some("com.android.systemui".into()),
                kind: WindowKind::System,
                focused: false,
                layer: None,
                touchable: None,
                touchable_rects: Vec::new(),
            },
            WindowInfo {
                package: Some("com.android.systemui".into()),
                kind: WindowKind::System,
                focused: false,
                layer: None,
                touchable: None,
                touchable_rects: Vec::new(),
            },
        ],
        unreadable: 1,
        application_windows: Some(1),
    }
}

/// A consumer read the failure's element list as the whole screen and
/// built a detector on it; on Android the list was always the status bar.
/// The failure now says which windows the screen held, whose they were,
/// and how many elements the list is out of.
#[test]
fn a_failure_names_the_windows_and_how_many_elements_the_list_is_out_of() {
    let f = ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "no element matched".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(facts_like_a_consumers_android_failure()),
    );
    let p = f.to_prompt();
    assert!(
        p.contains(
            "  on screen: dev.smix.fixture (application, focused) · com.android.systemui (system) ×2 · 1 window unreadable"
        ),
        "{p}"
    );
    assert!(
        p.contains("  visible elements (10 of 30, the focused app's first):"),
        "{p}"
    );
}

/// A screen whose windows are all the system's says so: an element missing
/// from it may be in an app window the reader did not have.
#[test]
fn a_screen_with_no_application_window_says_so() {
    let mut facts = facts_like_a_consumers_android_failure();
    facts
        .windows
        .retain(|w| w.kind != smix_screen::WindowKind::Application);
    facts.unreadable = 0;
    facts.application_windows = Some(0);
    assert_eq!(facts.windows.len(), 2);
    let f = ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ScreenNotRead),
            message: "x".into(),
            ..FailureInit::caused_by(FailureCode::ScreenNotRead.usual_cause())
        }
        .with_screen(facts),
    );
    let p = f.to_prompt();
    assert!(
        p.contains("  on screen: com.android.systemui (system) ×2 · no application window\n"),
        "{p}"
    );
    let with_app = ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "x".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(facts_like_a_consumers_android_failure()),
    );
    assert!(!with_app.to_prompt().contains("no application window"));
}

#[test]
fn the_screen_travels_in_the_json_and_stays_out_when_there_is_none() {
    let with = ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: "x".into(),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(facts_like_a_consumers_android_failure()),
    );
    let v = serde_json::to_value(&with).unwrap();
    assert_eq!(v["visibleTotal"], 30);
    assert_eq!(v["windows"][0]["package"], "dev.smix.fixture");
    assert_eq!(v["unreadableWindows"], 1);

    let without = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: "x".into(),
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    });
    let v = serde_json::to_value(&without).unwrap();
    for k in ["visibleTotal", "windows", "unreadableWindows"] {
        assert!(
            v.get(k).is_none(),
            "{k} is on the wire with nothing to say: {v}"
        );
    }
}

#[test]
fn recorded_failure_keeps_its_wire_fields_suggestions_and_complete_prompt() {
    const WIRE: &str = include_str!("fixtures/expectation/wire.json");
    const PROMPT: &str = include_str!("fixtures/expectation/prompt.txt");
    let mut failure: ExpectationFailure = serde_json::from_str(WIRE).unwrap();
    failure.suggestions = build_suggestions(Some("Log in"), &failure.visible_elements);
    assert_eq!(serde_json::to_string_pretty(&failure).unwrap(), WIRE);
    assert_eq!(failure.to_prompt(), PROMPT);
    assert_eq!(failure.to_string(), PROMPT);
}
