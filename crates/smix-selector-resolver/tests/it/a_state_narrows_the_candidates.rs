//! `enabled`, `selected` and `checked` keep only the candidates in that
//! state. Three tabs share a label pattern and differ only in state, which
//! is the case a state exists to tell apart.

use smix_screen::{A11yNode, Rect, Role};
use smix_selector::{Modifiers, Pattern, Selector};
use smix_selector_resolver::resolve_selector_all as resolve;

fn node(id: &str) -> A11yNode {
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
        raw_type: "button".into(),
        element_type_raw: 9,
        role: None,
        identifier: Some(id.into()),
        label: Some(format!("tab {id}")),
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 20.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

fn screen(kids: Vec<A11yNode>) -> A11yNode {
    let mut root = node("root");
    root.label = None;
    root.bounds = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 800.0,
    };
    root.children = kids;
    root
}

fn tabs(state: Modifiers) -> Selector {
    Selector::Text {
        text: Pattern::Regex {
            regex: "^tab ".into(),
            flags: "i".into(),
        },
        modifiers: state,
    }
}

fn ids(tree: &A11yNode, s: &Selector) -> Vec<String> {
    resolve(tree, s)
        .iter()
        .filter_map(|n| n.identifier.clone())
        .collect()
}

#[test]
fn selected_keeps_the_selected_tab_and_false_keeps_the_rest() {
    let mut info = node("info");
    info.selected = true;
    let tree = screen(vec![node("logs"), info, node("device")]);
    let yes = Modifiers {
        selected: Some(true),
        ..Default::default()
    };
    assert_eq!(ids(&tree, &tabs(yes)), vec!["info"]);
    let no = Modifiers {
        selected: Some(false),
        ..Default::default()
    };
    assert_eq!(ids(&tree, &tabs(no)), vec!["logs", "device"]);
    assert_eq!(ids(&tree, &tabs(Modifiers::default())).len(), 3);
}

#[test]
fn enabled_false_keeps_the_disabled_one() {
    let mut off = node("off");
    off.enabled = false;
    let tree = screen(vec![node("on"), off]);
    let m = Modifiers {
        enabled: Some(false),
        ..Default::default()
    };
    assert_eq!(ids(&tree, &tabs(m)), vec!["off"]);
}

#[test]
fn checked_reads_android_s_answer_and_an_ios_switch_value() {
    // Android says
    let mut android_on = node("android_on");
    android_on.checked = Some(true);
    let mut android_off = node("android_off");
    android_off.checked = Some(false);
    // iOS: a switch whose value is 1, one whose value is 0, and a button
    // whose value happens to be 1, which cannot be checked
    let mut ios_on = node("ios_on");
    ios_on.role = Some(Role::Switch);
    ios_on.value = Some("1".into());
    let mut ios_off = node("ios_off");
    ios_off.role = Some(Role::Switch);
    ios_off.value = Some("0".into());
    let mut button_one = node("button_one");
    button_one.role = Some(Role::Button);
    button_one.value = Some("1".into());
    let tree = screen(vec![android_on, android_off, ios_on, ios_off, button_one]);
    let yes = Modifiers {
        checked: Some(true),
        ..Default::default()
    };
    assert_eq!(ids(&tree, &tabs(yes)), vec!["android_on", "ios_on"]);
    let no = Modifiers {
        checked: Some(false),
        ..Default::default()
    };
    assert_eq!(
        ids(&tree, &tabs(no)),
        vec!["android_off", "ios_off", "button_one"]
    );
}

#[test]
fn a_switch_that_says_on_in_words_and_no_checked_is_not_checked() {
    let mut said = node("wifi");
    said.role = Some(Role::Switch);
    said.value = Some("On".into());
    assert!(!smix_selector_resolver::is_checked(&said));
    said.value = Some("1".into());
    assert!(smix_selector_resolver::is_checked(&said));
}
