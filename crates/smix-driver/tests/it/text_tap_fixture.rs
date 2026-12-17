use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, IosDriver, Platform};
use smix_screen::{A11yNode, Rect, Role};
use smix_selector::{Modifiers, Selector, True};

use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, base, node};
use crate::plain_runner::{Answer, runner};

pub(crate) const BOTH: [Platform; 2] = [Platform::Ios, Platform::Android];
pub(crate) const FIELD: Rect = Rect {
    x: 40.0,
    y: 400.0,
    w: 300.0,
    h: 44.0,
};
pub(crate) const HEADING: Rect = Rect {
    x: 40.0,
    y: 100.0,
    w: 300.0,
    h: 30.0,
};
pub(crate) const OTHER_VALUE: &str = "unrelated-field-value-marker";

pub(crate) fn screen(children: Vec<A11yNode>) -> A11yNode {
    node(
        None,
        "application",
        Rect {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 800.0,
        },
        children,
    )
}

pub(crate) fn field(value: Option<&str>) -> A11yNode {
    let mut field = field_as(value, "textField", None);
    field.role = Some(Role::TextField);
    field
}

/// The field with no role, which the tree read derives from `raw_type`.
pub(crate) fn field_as(value: Option<&str>, raw_type: &str, placeholder: Option<&str>) -> A11yNode {
    let mut field = node(Some("Email"), raw_type, FIELD, vec![]);
    field.identifier = Some("email".into());
    field.value = value.map(String::from);
    field.placeholder_value = placeholder.map(String::from);
    field
}

pub(crate) fn heading(platform: Platform) -> A11yNode {
    let label = (platform == Platform::Ios).then_some("Email");
    let mut heading = node(label, "staticText", HEADING, vec![]);
    heading.role = Some(Role::StaticText);
    heading.text = (platform == Platform::Android).then(|| "Email".into());
    heading
}

pub(crate) fn id(id: &str) -> Selector {
    Selector::Id {
        id: id.into(),
        modifiers: Modifiers::default(),
    }
}

pub(crate) fn focused() -> Selector {
    Selector::Focused {
        focused: True(true),
    }
}

pub(crate) fn ok(body: Value) -> Answer {
    Answer::new("200 OK", body.to_string())
}

pub(crate) fn matched() -> Value {
    json!({"ok": true, "method": "setText", "readOutcome": "matched", "beforeLength": 0,
        "heldLength": 6, "typedLength": 6, "focusJudged": "in"})
}

pub(crate) fn cleared() -> Value {
    json!({"ok": true, "status": "ok", "held": 0, "heldLength": 0, "beforeLength": 7,
        "focusJudged": "in"})
}

pub(crate) fn refused(takes_text: bool) -> Value {
    json!({"ok": false, "error": "focus_not_in_target", "tappedTakesText": takes_text,
        "focused": {"identifier": "other-field", "type": "other-type", "frame": [10, 20, 100, 50]},
        "waitedMs": 6000, "saw": OTHER_VALUE})
}

pub(crate) fn route(platform: Platform, clear: bool) -> &'static str {
    match (platform, clear) {
        (Platform::Ios, false) => "/fill",
        (Platform::Ios, true) => "/clear",
        (Platform::Android, false) => "/input-text",
        (Platform::Android, true) => "/clear-text",
    }
}

pub(crate) fn stand_in(tree: &A11yNode, land: &A11yNode, responses: &[(&str, Answer)]) -> Runner {
    let name = land.identifier.as_deref().unwrap_or_default();
    let label = land.label.as_deref().unwrap_or_default();
    let mut paths = vec![
        (
            "/tree",
            Answer::new("200 OK", serde_json::to_string(tree).unwrap()),
        ),
        (
            "/display",
            ok(json!({"width": 400, "height": 800, "pixelsPerPoint": 1.0})),
        ),
        (
            "/tap-at-norm-coord",
            ok(json!({"ok": true, "complete": true, "chain": [{
                "identifier": name, "label": label, "frame": land.bounds
            }]})),
        ),
    ];
    paths.extend_from_slice(responses);
    runner(&paths, Answer::new("404 Not Found", ""))
}

pub(crate) fn driver(platform: Platform, runner: &Runner) -> Box<dyn Driver> {
    driver_with_settle(platform, runner, Settle::new(Duration::ZERO, 1))
}

pub(crate) fn driver_with_settle(
    platform: Platform,
    runner: &Runner,
    settle: Settle,
) -> Box<dyn Driver> {
    let client = HttpRunnerClient::with_base(base(runner));
    match platform {
        Platform::Ios => {
            let mut driver = IosDriver::new(client);
            driver.set_settle(settle);
            Box::new(driver)
        }
        Platform::Android => {
            let mut driver = AndroidDriver::new(client);
            driver.set_settle(settle);
            Box::new(driver)
        }
    }
}
