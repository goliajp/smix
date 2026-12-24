//! Screens for a stand-in app to show.

/// A screen holding `ids`, one under the other.
pub(crate) fn a_screen_of(ids: &[&str]) -> smix_sdk::A11yNode {
    let node = |raw: &str, id: &str, y: usize, h: usize, children: Vec<serde_json::Value>| {
        serde_json::json!({
            "rawType": raw, "identifier": id, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0, "y": y, "w": 390, "h": h}, "children": children
        })
    };
    let buttons = ids
        .iter()
        .enumerate()
        .map(|(i, id)| node("button", id, 100 + 60 * i, 40, vec![]))
        .collect();
    serde_json::from_value(node("application", "", 0, 844, buttons)).expect("a tree")
}
