use super::*;
use smix_screen::{A11yNode, Rect, Role};

fn node(id: Option<&str>, text: Option<&str>) -> A11yNode {
    A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
        raw_type: "any".into(),
        element_type_raw: 1,
        role: Some(Role::Button),
        identifier: id.map(String::from),
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: text.map(String::from),
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

#[test]
fn suggest_id_wildcard() {
    let root = A11yNode {
        visible_bounds: None,
        children: vec![
            node(Some("qa-chip-a"), Some("Chip A")),
            node(Some("qa-chip-b"), Some("Chip B")),
            node(Some("other"), Some("Other")),
        ],
        ..node(None, None)
    };
    let out = suggest_selectors(&root, "id: qa-*");
    assert!(out.iter().any(|c| c.spec == "id: qa-chip-a"));
    assert!(out.iter().any(|c| c.spec == "id: qa-chip-b"));
    assert!(!out.iter().any(|c| c.spec == "id: other"));
}

#[test]
fn suggest_text_case_insensitive() {
    let root = A11yNode {
        visible_bounds: None,
        children: vec![node(None, Some("Sign In")), node(None, Some("Log Out"))],
        ..node(None, None)
    };
    let out = suggest_selectors(&root, "sign");
    assert!(out.iter().any(|c| c.spec == "text: \"Sign In\""));
}

#[test]
fn diff_clean_when_identical() {
    let root = A11yNode {
        visible_bounds: None,
        children: vec![node(Some("a"), Some("hi"))],
        ..node(None, None)
    };
    let diff = diff_a11y_trees(&root, &root);
    assert!(diff.is_clean());
}

#[test]
fn diff_reports_missing() {
    let base = A11yNode {
        visible_bounds: None,
        children: vec![node(Some("a"), Some("hi")), node(Some("b"), Some("bye"))],
        ..node(None, None)
    };
    let curr = A11yNode {
        visible_bounds: None,
        children: vec![node(Some("a"), Some("hi"))],
        ..node(None, None)
    };
    let diff = diff_a11y_trees(&base, &curr);
    assert!(!diff.is_clean());
    assert!(diff.missing.iter().any(|k| k.contains("#b")));
}

#[test]
fn diff_reports_drift() {
    let base = A11yNode {
        visible_bounds: None,
        children: vec![node(Some("a"), Some("hi"))],
        ..node(None, None)
    };
    let curr = A11yNode {
        visible_bounds: None,
        children: vec![node(Some("a"), Some("hello"))],
        ..node(None, None)
    };
    let diff = diff_a11y_trees(&base, &curr);
    assert!(!diff.is_clean());
    assert_eq!(diff.drifted.len(), 1);
    assert_eq!(diff.drifted[0].baseline, "hi");
    assert_eq!(diff.drifted[0].current, "hello");
}
