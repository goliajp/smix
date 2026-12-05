use super::tests::node;
use super::*;

fn named(prefix: &str, n: usize) -> Vec<A11yNode> {
    (0..n)
        .map(|i| node("button", Some(&format!("{prefix}_{i}")), None, vec![]))
        .collect()
}

fn window(package: &str, kind: WindowKind, focused: bool, kids: Vec<A11yNode>) -> A11yNode {
    let mut w = node("android.widget.FrameLayout", None, None, kids);
    w.window = Some(WindowInfo {
        package: Some(package.into()),
        kind,
        focused,
        layer: None,
        touchable: None,
        touchable_rects: Vec::new(),
    });
    w
}

/// The shape a consumer's failure had: the status bar is a window of
/// its own and the runner lists it first, so a pre-order walk capped
/// at ten never reached the app. They built a "the emulator stopped
/// serving the app" detector on that list and it called every
/// Android failure blind.
fn android_screen() -> A11yNode {
    let mut app_kids = vec![node(
        "staticText",
        Some("app_title"),
        Some("Grid views"),
        vec![],
    )];
    app_kids.extend(named("app_row", 11));
    let mut root = node(
        "android.view.WindowRoot",
        None,
        None,
        vec![
            window(
                "com.android.systemui",
                WindowKind::System,
                false,
                named("status_bar", 15),
            ),
            window("dev.smix.fixture", WindowKind::Application, true, app_kids),
            window(
                "com.android.systemui",
                WindowKind::System,
                false,
                named("nav_bar", 3),
            ),
        ],
    );
    root.unreadable_windows = Some(1);
    root
}

#[test]
fn the_focused_app_is_listed_before_the_status_bar() {
    let facts = screen_facts(&android_screen(), 10);
    assert_eq!(
        facts.elements[0].id.as_deref(),
        Some("app_title"),
        "the first element a failure names is the app's, not the system's"
    );
    let system: Vec<_> = facts
        .elements
        .iter()
        .filter_map(|e| e.id.as_deref())
        .filter(|id| id.starts_with("status_bar") || id.starts_with("nav_bar"))
        .collect();
    assert!(
        system.is_empty(),
        "system chrome in the first ten: {system:?}"
    );
}

#[test]
fn the_total_is_counted_before_the_list_is_cut() {
    let tree = android_screen();
    let facts = screen_facts(&tree, 10);
    let worded = collect_visible_summaries(&tree, usize::MAX)
        .iter()
        .skip(10)
        .filter(|e| crate::facts::carries_words(e))
        .count();
    assert_eq!(facts.elements.len(), 10 + worded);
    assert_eq!(facts.total, 30, "12 app + 15 status bar + 3 nav bar");
    assert_eq!(
        facts.total,
        collect_visible_summaries(&tree, usize::MAX).len()
    );
}

#[test]
fn the_windows_are_named_focused_first_with_the_unreadable_counted() {
    let facts = screen_facts(&android_screen(), 10);
    let names: Vec<_> = facts
        .windows
        .iter()
        .map(|w| (w.package.as_deref(), w.kind, w.focused))
        .collect();
    assert_eq!(
        names,
        vec![
            (Some("dev.smix.fixture"), WindowKind::Application, true),
            (Some("com.android.systemui"), WindowKind::System, false),
            (Some("com.android.systemui"), WindowKind::System, false),
        ]
    );
    assert_eq!(facts.unreadable, 1);
}

#[test]
fn a_tree_without_windows_keeps_its_order() {
    let tree = node(
        "application",
        Some("jp.golia.smix.fixture"),
        None,
        vec![node("window", None, None, named("row", 12))],
    );
    let facts = screen_facts(&tree, 10);
    let ids: Vec<_> = facts.elements.iter().filter_map(|e| e.id.clone()).collect();
    let before: Vec<_> = collect_visible_summaries(&tree, 10)
        .into_iter()
        .filter_map(|e| e.id)
        .collect();
    assert_eq!(ids, before);
    assert!(facts.windows.is_empty());
    assert_eq!(facts.unreadable, 0);
}
