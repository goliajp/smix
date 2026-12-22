use super::*;
use smix_screen::A11yNode;

fn node_with_identifier(id: Option<&str>) -> A11yNode {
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
        raw_type: "application".into(),
        element_type_raw: 1,
        role: None,
        identifier: id.map(str::to_string),
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: smix_screen::Rect {
            x: 0.0,
            y: 0.0,
            w: 390.0,
            h: 844.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

/// The bundle id has been on the wire all along: the runner sets it
/// as the tree root's identifier so host-side smoke can assert on
/// it. The ledger recorded this field as having no honest source
/// outside the runner, which was wrong.
#[test]
fn describe_meta_front_app_reads_tree_root_identifier() {
    let tree = node_with_identifier(Some("com.apple.Preferences"));
    assert_eq!(
        front_app_of(&tree).as_deref(),
        Some("com.apple.Preferences")
    );
}

/// None, not "". An empty string is "I don't know" wearing the
/// costume of "I know" — the exact confusion this segment exists to
/// remove.
#[test]
fn describe_meta_front_app_is_none_without_root_identifier() {
    assert_eq!(front_app_of(&node_with_identifier(None)), None);
    assert_eq!(front_app_of(&node_with_identifier(Some(""))), None);
}

#[test]
fn describe_meta_captured_at_is_unix_millis() {
    // 2026-01-01T00:00:00Z in ms. A seconds-based clock would be
    // ~1000x smaller and fail here rather than silently mislabel.
    assert!(captured_at_unix_millis() > 1_767_225_600_000.0);
}

/// describe() does not own `summary`; the field docs say the caller
/// fills it. Pinned so "it's empty" reads as the contract rather
/// than as the same omission the other two fields had.
#[test]
fn describe_meta_summary_is_not_produced_here() {
    assert_eq!(smix_screen::ScreenDescription::default().summary, "");
}
