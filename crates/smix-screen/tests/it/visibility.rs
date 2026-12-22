//! Unit tests for smix-screen visibility primitives.
//!
//! Behavioral contract covered: zero-bounds reject / unknown-root pass /
//! intersection check / cases F-K viewport contains children.

use smix_screen::{A11yNode, Rect, is_visible_enough, visible_area};

fn mk(bounds: Rect) -> A11yNode {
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
        raw_type: "other".into(),
        element_type_raw: 1,
        role: None,
        identifier: None,
        label: None,
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds,
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

// ---- is_visible_enough --------------------------------------------------

#[test]
fn is_visible_enough_zero_width_returns_false() {
    let node = mk(rect(0.0, 0.0, 0.0, 10.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(!is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_zero_height_returns_false() {
    let node = mk(rect(0.0, 0.0, 10.0, 0.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(!is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_negative_width_returns_false() {
    let node = mk(rect(0.0, 0.0, -1.0, 10.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(!is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_unknown_root_conservative_pass() {
    // A tree whose bounds have w/h ≤ 0 means the viewport is unknown, so
    // visibility can't be judged — pass conservatively rather than reject.
    let node = mk(rect(50.0, 50.0, 10.0, 10.0));
    let tree = mk(rect(0.0, 0.0, 0.0, 0.0));
    assert!(is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_in_view_passes() {
    let node = mk(rect(20.0, 100.0, 200.0, 44.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_completely_offscreen_returns_false() {
    let node = mk(rect(500.0, 1000.0, 50.0, 50.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(!is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_partial_overlap_passes() {
    // node.x range = [380, 400] overlaps tree.x range = [0, 390] in (380, 390).
    let node = mk(rect(380.0, 100.0, 20.0, 20.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(is_visible_enough(&node, &tree));
}

#[test]
fn is_visible_enough_edge_touching_not_enough() {
    // node.x = 390 (= tree.x + tree.w), 0-width intersection → false.
    let node = mk(rect(390.0, 100.0, 20.0, 20.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert!(!is_visible_enough(&node, &tree));
}

// ---- visible_area -------------------------------------------------------

#[test]
fn visible_area_zero_bounds_returns_zero() {
    let node = mk(rect(50.0, 50.0, 0.0, 0.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert_eq!(visible_area(&node, &tree), 0.0);
}

#[test]
fn visible_area_unknown_root_returns_node_area() {
    let node = mk(rect(50.0, 50.0, 10.0, 5.0));
    let tree = mk(rect(0.0, 0.0, 0.0, 0.0));
    assert_eq!(visible_area(&node, &tree), 50.0); // 10 * 5
}

#[test]
fn visible_area_fully_inside_returns_node_area() {
    let node = mk(rect(50.0, 100.0, 10.0, 20.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert_eq!(visible_area(&node, &tree), 200.0); // 10 * 20
}

#[test]
fn visible_area_partial_overlap_returns_intersection() {
    // node.x range = [380, 410], tree.x range = [0, 390]. overlap x = [380, 390], width = 10.
    // node.y range = [100, 120], fully inside tree.y range. height = 20.
    let node = mk(rect(380.0, 100.0, 30.0, 20.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert_eq!(visible_area(&node, &tree), 200.0); // 10 * 20
}

#[test]
fn visible_area_offscreen_returns_zero() {
    let node = mk(rect(500.0, 1000.0, 50.0, 50.0));
    let tree = mk(rect(0.0, 0.0, 390.0, 844.0));
    assert_eq!(visible_area(&node, &tree), 0.0);
}

// ---- serde JSON round-trip (wire compat with swift-bridge /tree) --------

#[test]
fn a11y_node_serde_round_trip_camel_case() {
    // Wire (Swift side) emits camelCase (rawType, placeholderValue, hasFocus).
    // Our serde rename_all = "camelCase" must round-trip identically.
    let json = r#"{
        "rawType": "staticText",
        "role": "staticText",
        "label": "Hello",
        "bounds": { "x": 0, "y": 0, "w": 10, "h": 10 },
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true,
        "children": []
    }"#;
    let node: A11yNode = serde_json::from_str(json).expect("parse");
    assert_eq!(node.label.as_deref(), Some("Hello"));
    assert!(node.children.is_empty());
    let reserialized = serde_json::to_string(&node).expect("serialize");
    let parsed_back: A11yNode = serde_json::from_str(&reserialized).expect("re-parse");
    assert_eq!(node, parsed_back);
}

#[test]
fn a_touch_delegate_area_from_the_android_runner_reaches_the_node() {
    // the shape RunnerWire.nodeJson writes for a checkbox a TouchDelegate widens
    let json = r#"{
        "rawType": "android.widget.CheckBox",
        "identifier": "checkbox-device",
        "bounds": { "x": 900, "y": 410, "w": 45, "h": 45 },
        "touchBounds": { "x": 860, "y": 370, "w": 126, "h": 126 },
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true,
        "children": []
    }"#;
    let node: A11yNode = serde_json::from_str(json).expect("parse");
    let t = node.touch_bounds.expect("touchBounds read");
    assert_eq!((t.x, t.y, t.w, t.h), (860.0, 370.0, 126.0, 126.0));
    let out = serde_json::to_string(&node).expect("serialize");
    assert!(out.contains(r#""touchBounds":{"#), "{out}");
    let plain: A11yNode =
        serde_json::from_str(&out.replace("touchBounds", "ignored")).expect("parse");
    assert!(plain.touch_bounds.is_none());
    assert!(
        !serde_json::to_string(&plain)
            .unwrap()
            .contains("touchBounds")
    );
}

#[test]
fn a11y_node_serde_terminal_node_no_children_field() {
    // Forward-compat: a JSON terminal that omits "children" entirely should
    // still parse (default-derived to Vec::new()).
    let json = r#"{
        "rawType": "other",
        "bounds": { "x": 0, "y": 0, "w": 10, "h": 10 },
        "enabled": true,
        "selected": false,
        "hasFocus": false,
        "visible": true
    }"#;
    let node: A11yNode = serde_json::from_str(json).expect("parse");
    assert!(node.children.is_empty());
}

#[test]
fn a_touch_delegate_area_the_runner_added_to_the_probe_tree_reaches_the_node() {
    let json = r#"{"screen":[1080,2340],"roots":[{"id":1,"bounds":[0,0,1080,2340],"children":[
        {"id":3,"resourceId":"delegate_check","className":"android.widget.CheckBox",
         "bounds":[110,385,176,451],"touchBounds":[44,319,242,517],"children":[]},
        {"id":4,"resourceId":"delegate_plain","bounds":[0,561,66,627],"children":[]}]}]}"#;
    let root = smix_screen::probe_tree_to_a11y(json).expect("probe tree");
    let find = |id: &str| {
        fn walk<'a>(n: &'a A11yNode, id: &str) -> Option<&'a A11yNode> {
            if n.identifier.as_deref() == Some(id) {
                return Some(n);
            }
            n.children.iter().find_map(|c| walk(c, id))
        }
        walk(&root, id).cloned().expect("node")
    };
    let t = find("delegate_check").touch_bounds.expect("touchBounds");
    assert_eq!((t.x, t.y, t.w, t.h), (44.0, 319.0, 198.0, 198.0));
    assert!(find("delegate_plain").touch_bounds.is_none());
}

/// The probe's selected and checked arrive on the tree, and a probe that
/// does not say leaves a node unselected and not checkable.
#[test]
fn the_probe_s_selected_and_checked_reach_the_tree() {
    let json = r#"{"screen":[1080,2400],"roots":[{"id":1,"bounds":[0,0,1080,2400],"children":[
        {"id":2,"testTag":"tab_info","text":"Info","bounds":[0,0,360,120],"selected":true,"children":[]},
        {"id":3,"testTag":"wifi","text":"Wi-Fi","bounds":[0,200,1080,320],"selected":false,"checked":true,"children":[]},
        {"id":4,"testTag":"old","text":"Older probe","bounds":[0,400,1080,520],"children":[]}]}]}"#;
    let root = smix_screen::probe_tree_to_a11y(json).expect("probe tree");
    let find = |id: &str| {
        fn walk<'a>(n: &'a A11yNode, id: &str) -> Option<&'a A11yNode> {
            if n.identifier.as_deref() == Some(id) {
                return Some(n);
            }
            n.children.iter().find_map(|c| walk(c, id))
        }
        walk(&root, id).cloned().expect("node")
    };
    let info = find("tab_info");
    assert_eq!((info.selected, info.checked), (true, None));
    let wifi = find("wifi");
    assert_eq!((wifi.selected, wifi.checked), (false, Some(true)));
    let old = find("old");
    assert_eq!((old.selected, old.checked), (false, None));
}

/// Where a node stands among its siblings as drawn, and whether it acts on
/// a touch: from the Android runner's tree, and absent from an older one's.
#[test]
fn the_drawing_order_and_who_takes_touches_reach_the_node_and_go_out_again() {
    let json = r#"{
        "rawType": "android.widget.FrameLayout",
        "bounds": { "x": 0, "y": 0, "w": 10, "h": 10 },
        "drawingOrder": 3,
        "takesTouches": true,
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": []
    }"#;
    let node: A11yNode = serde_json::from_str(json).expect("parse");
    let out = serde_json::to_string(&node).expect("serialize");
    assert!(out.contains(r#""drawingOrder":3"#), "{out}");
    assert!(out.contains(r#""takesTouches":true"#), "{out}");
    let older = json
        .replace("drawingOrder", "ignored")
        .replace("takesTouches", "unread");
    let older: A11yNode = serde_json::from_str(&older).expect("parse");
    let out = serde_json::to_string(&older).expect("serialize");
    assert!(
        !out.contains("drawingOrder") && !out.contains("takesTouches"),
        "{out}"
    );
}

/// The order a probe gives is carried, a node it gives none stays without
/// one, and so does every node of a probe that says who takes a touch and
/// not the order (26).
#[test]
fn the_probe_s_order_and_who_takes_touches_reach_the_node() {
    let json = r#"{"screen":[1080,2340],"roots":[{"id":1,"bounds":[0,0,1080,2340],"children":[
        {"id":2,"testTag":"under","bounds":[0,0,100,100],"touch":"through","drawingOrder":1},
        {"id":3,"testTag":"own-code","bounds":[0,0,100,100],"touch":"maybe"},
        {"id":4,"testTag":"over","bounds":[0,0,100,100],"touch":"takes","drawingOrder":3},
        {"id":5,"testTag":"older","bounds":[0,0,100,100],"drawingOrder":4}]}]}"#;
    let said = |json: &str| -> Vec<(Option<u64>, Option<bool>)> {
        let root = smix_screen::probe_tree_to_a11y(json).expect("probe tree");
        let page = serde_json::to_value(&root.children[0]).expect("serialize");
        assert_eq!(page.get("drawingOrder"), None, "{page}");
        let children = page["children"].as_array().expect("children");
        children
            .iter()
            .map(|c| (c["drawingOrder"].as_u64(), c["takesTouches"].as_bool()))
            .collect()
    };
    let taking = [Some(false), None, Some(true), None];
    let orders = [Some(1), None, Some(3), Some(4)];
    let want: Vec<_> = orders.into_iter().zip(taking).collect();
    assert_eq!(said(json), want);

    let mut older = json.to_string();
    for order in [1, 3, 4] {
        older = older.replace(&format!(r#","drawingOrder":{order}"#), "");
    }
    assert!(!older.contains("drawingOrder"), "{older}");
    assert_eq!(said(&older), taking.map(|t| (None, t)));
}
