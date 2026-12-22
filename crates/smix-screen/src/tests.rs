use super::*;

#[test]
fn a_control_docked_past_the_edge_shows_part_of_itself() {
    let mut tree = node("application", None, None, vec![]);
    tree.bounds = Rect {
        x: 0.0,
        y: 0.0,
        w: 1080.0,
        h: 2400.0,
    };
    let mut fab = node("button", Some("fab"), None, vec![]);
    // Android: the reader says what shows
    fab.bounds = Rect {
        x: 980.0,
        y: 1955.0,
        w: 178.0,
        h: 178.0,
    };
    fab.visible_bounds = Some(Rect {
        x: 980.0,
        y: 1955.0,
        w: 100.0,
        h: 178.0,
    });
    let f = shown_fraction(&fab, &tree).unwrap();
    assert!((f - 100.0 / 178.0).abs() < 1e-9, "{f}");
    // iOS: the frame, cut to the screen
    fab.visible_bounds = None;
    let f = shown_fraction(&fab, &tree).unwrap();
    assert!((f - 100.0 / 178.0).abs() < 1e-9, "{f}");
    fab.bounds.x = 500.0;
    assert_eq!(shown_fraction(&fab, &tree), Some(1.0));
    fab.bounds.x = 2000.0;
    assert_eq!(shown_fraction(&fab, &tree), Some(0.0));
    fab.bounds.w = 0.0;
    assert_eq!(shown_fraction(&fab, &tree), None);
}

pub(super) fn node(
    raw_type: &str,
    id: Option<&str>,
    label: Option<&str>,
    children: Vec<A11yNode>,
) -> A11yNode {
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
        raw_type: raw_type.into(),
        element_type_raw: 1,
        role: role_from_raw_type(raw_type),
        identifier: id.map(str::to_string),
        label: label.map(str::to_string),
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children,
    }
}

/// A real app tree, in miniature: the button is buried under layers of
/// anonymous layout. Measured on a stock Settings screen, 120 of 166
/// visible nodes look like these wrappers.
fn scaffolded_tree() -> A11yNode {
    node(
        "application",
        Some("com.apple.Preferences"),
        Some("Settings"),
        vec![node(
            "window",
            None,
            None,
            vec![node(
                "other",
                None,
                None,
                vec![node(
                    "other",
                    None,
                    None,
                    vec![node(
                        "other",
                        None,
                        None,
                        vec![node(
                            "button",
                            Some("com.apple.settings.general"),
                            Some("General"),
                            vec![],
                        )],
                    )],
                )],
            )],
        )],
    )
}

#[test]
fn anonymous_scaffolding_does_not_take_up_the_reader_s_slots() {
    // The failure surface asks for ten. Spending nine on `other → other →
    // other` tells the reader nothing about the screen.
    let got = collect_visible_summaries(&scaffolded_tree(), 10);
    assert!(
        got.iter()
            .all(|s| s.role.is_some() || s.name.is_some() || s.id.is_some() || s.text.is_some()),
        "every entry must be something a reader can recognize; got {got:?}"
    );
}

#[test]
fn the_element_a_reader_wants_survives_a_small_limit() {
    // Before the filter, a limit of 3 returned application + window +
    // other, and the button — the thing you would tap — never appeared.
    let got = collect_visible_summaries(&scaffolded_tree(), 3);
    assert!(
        got.iter()
            .any(|s| s.id.as_deref() == Some("com.apple.settings.general")),
        "the named button must reach a short list; got {got:?}"
    );
}

#[test]
fn a_node_with_an_id_but_no_role_still_counts() {
    // Role is None for uncurated types. An id alone is plenty to act on.
    let tree = node("other", Some("qa-bubble"), None, vec![]);
    let got = collect_visible_summaries(&tree, 10);
    assert_eq!(got.len(), 1, "an id is identity enough; got {got:?}");
}

#[test]
fn invisible_and_disabled_nodes_stay_out() {
    let mut hidden = node("button", Some("hidden-btn"), None, vec![]);
    hidden.visible = false;
    let mut off = node("button", Some("disabled-btn"), None, vec![]);
    off.enabled = false;
    let tree = node("application", Some("app"), None, vec![hidden, off]);
    let got = collect_visible_summaries(&tree, 10);
    assert_eq!(
        got.len(),
        1,
        "only the app node is visible+enabled; got {got:?}"
    );
}
