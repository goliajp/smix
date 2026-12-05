use super::tests::node;
use super::*;

fn screen() -> A11yNode {
    let keys: Vec<A11yNode> = ('a'..='z')
        .map(|c| node("key", Some(&c.to_string()), None, vec![]))
        .collect();
    node(
        "application",
        Some("app"),
        None,
        vec![
            node("textField", Some("email"), None, vec![]),
            node("keyboard", Some("kb"), None, keys),
        ],
    )
}

#[test]
fn the_keys_are_left_out_but_the_keyboard_is_not() {
    let ids: Vec<_> = collect_visible_summaries(&screen(), 1000)
        .into_iter()
        .filter_map(|s| s.id)
        .collect();
    assert!(ids.contains(&"email".to_string()));
    assert!(
        ids.contains(&"kb".to_string()),
        "a keyboard covering the target is the explanation for a failure"
    );
    assert!(!ids.contains(&"a".to_string()), "got {ids:?}");
}

/// A consumer's screen: the activity, a page, an export sheet over the
/// lower part of the page, and a time-range page over everything. The
/// sheet is the only root every other contains, and the shape rule
/// took it for the one in front: the page on top vanished from the tree.
#[test]
fn the_topmost_window_that_takes_every_touch_is_the_one_in_front() {
    let root = |tag: &str, y: i32, modal: bool| {
        format!(
            r#"{{"id":1,"testTag":"{tag}","bounds":[0,{y},1080,2400],"visibleBounds":[0,{y},1080,2400],"visible":true,"children":[],"modal":{modal}}}"#
        )
    };
    let json = format!(
        r#"{{"screen":[1080,2400],"roots":[{},{},{},{}]}}"#,
        root("activity", 0, true),
        root("page", 0, true),
        root("export", 1477, true),
        root("range", 0, true),
    );
    let tree = probe_tree_to_a11y(&json).expect("a tree");
    let tags: Vec<_> = tree
        .children
        .iter()
        .filter_map(|c| c.identifier.clone())
        .collect();
    assert_eq!(tags, vec!["range"]);
}

#[test]
fn a_window_that_lets_touches_through_hides_nothing() {
    let json = r#"{"screen":[1080,2400],"roots":[
            {"id":1,"testTag":"activity","bounds":[0,0,316,397],"visibleBounds":[0,0,316,397],"visible":true,"children":[],"modal":true},
            {"id":2,"testTag":"popup","bounds":[0,400,1080,800],"visibleBounds":[0,400,1080,800],"visible":true,"children":[],"modal":false}
        ]}"#;
    let tree = probe_tree_to_a11y(json).expect("a tree");
    let tags: Vec<_> = tree
        .children
        .iter()
        .filter_map(|c| c.identifier.clone())
        .collect();
    assert_eq!(tags, vec!["activity", "popup"]);
}

/// A Compose activity's root is as small as its content, and a page
/// over it is the whole screen: the shape rule kept the activity.
#[test]
fn a_page_over_a_small_compose_root_is_the_one_in_front() {
    let json = r#"{"screen":[1080,2400],"roots":[
            {"id":1,"testTag":"activity","bounds":[0,0,316,397],"visibleBounds":[0,0,316,397],"visible":true,"children":[],"modal":true},
            {"id":2,"testTag":"page","bounds":[0,0,1080,2400],"visibleBounds":[0,0,1080,2400],"visible":true,"children":[],"modal":true}
        ]}"#;
    let tree = probe_tree_to_a11y(json).expect("a tree");
    let tags: Vec<_> = tree
        .children
        .iter()
        .filter_map(|c| c.identifier.clone())
        .collect();
    assert_eq!(tags, vec!["page"]);
}

#[test]
fn asking_for_the_keys_gets_them() {
    let ids: Vec<_> = collect_visible_summaries_with(&screen(), 1000, true)
        .into_iter()
        .filter_map(|s| s.id)
        .collect();
    assert!(ids.contains(&"a".to_string()));
    assert_eq!(ids.len(), 29, "app + field + keyboard + 26 keys");
}
