//! An element whose label runs over several lines is found by every form
//! that reads a label, from a tree and a selector that both arrived as
//! JSON — which is how a runner sends the one and a caller the other.
//! Once the element is gone, the same selectors find nothing.

use smix_screen::A11yNode;
use smix_selector::Selector;
use smix_selector_resolver::resolve_selector_all as resolve;

const THREE_LINES: &str = "Clockwise: In (+1)\nCounter-clockwise: Out (-1)\nTrigger point: Feet";

fn row(y: f64, label: &str) -> serde_json::Value {
    serde_json::json!({
        "rawType": "staticText", "elementTypeRaw": 48, "label": label,
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": y, "w": 390.0, "h": 60.0}
    })
}

/// The screen as the bytes a runner answers with, parsed back.
fn screen(rows: &[&str]) -> A11yNode {
    let children: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, label)| row(100.0 + 80.0 * i as f64, label))
        .collect();
    let wire = serde_json::to_string(&serde_json::json!({
        "rawType": "application", "label": "Fixture", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 0.0, "w": 390.0, "h": 844.0},
        "children": children
    }))
    .expect("a tree serialises");
    serde_json::from_str(&wire).expect("the tree a runner sends parses")
}

/// The selectors a caller can write for the three-line label, as JSON.
fn selectors() -> Vec<Selector> {
    let escaped = serde_json::to_string(THREE_LINES).expect("a string serialises");
    assert!(
        escaped.contains("\\n") && !escaped.contains('\n'),
        "the wire writes a line break as an escape: {escaped}"
    );
    [
        format!(r#"{{"text": {escaped}}}"#),
        format!(r#"{{"label": {escaped}}}"#),
        r#"{"text": {"regex": "Clockwise.*"}}"#.to_string(),
        r#"{"text": {"regex": "(?s)^Clockwise.*Feet$"}}"#.to_string(),
        r#"{"text": {"regex": "Clockwise[\\s\\S]*Feet"}}"#.to_string(),
        r#"{"text": {"regex": "(?m)^Trigger point: Feet$"}}"#.to_string(),
    ]
    .iter()
    .map(|json| serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}")))
    .collect()
}

#[test]
fn every_form_finds_the_one_element_with_the_three_line_label() {
    let tree = screen(&["1. Lobby Line", THREE_LINES, "Remove"]);
    let all = selectors();
    assert_eq!(all.len(), 6);
    for selector in &all {
        let found = resolve(&tree, selector);
        assert_eq!(found.len(), 1, "{selector:?}");
        assert_eq!(found[0].label.as_deref(), Some(THREE_LINES), "{selector:?}");
    }
}

#[test]
fn the_same_forms_find_nothing_once_it_is_gone() {
    let tree = screen(&["1. Lobby Line", "Remove"]);
    let all = selectors();
    assert_eq!(all.len(), 6);
    for selector in &all {
        assert_eq!(resolve(&tree, selector).len(), 0, "{selector:?}");
    }
}

#[test]
fn a_line_of_it_alone_is_not_the_label() {
    let tree = screen(&[THREE_LINES]);
    for json in [
        r#"{"text": "Clockwise: In (+1)"}"#,
        r#"{"label": "Clockwise: In (+1)"}"#,
        r#"{"text": "Clockwise: In (+1) Counter-clockwise: Out (-1) Trigger point: Feet"}"#,
        r#"{"text": "Clockwise: In (+1)\\nCounter-clockwise: Out (-1)\\nTrigger point: Feet"}"#,
        r#"{"text": {"regex": "Clockwise.*Feet"}}"#,
    ] {
        let selector: Selector = serde_json::from_str(json).expect(json);
        assert_eq!(resolve(&tree, &selector).len(), 0, "{json}");
    }
}
