//! Where a touch reaches an element near the keyboard, read from a real
//! tree with the row of suggestions above the keys.

use super::uncovered::{android, at, node, r, window};
use smix_host_coord_resolver::{Covering, Touchable, touch_point};
use smix_screen::{A11yNode, Rect, WindowKind};

/// The fixture app's first screen on an iPhone with the keyboard up, as its
/// runner read it: the ask button at (171,559 93×42) sits between
/// the row of suggestions above the keys (from y 546) and the keys (from
/// y 590). The element the tree calls the keyboard holds only the keys; a
/// container of it holds the row above them too, and a touch anywhere in
/// that container goes to the keyboard.
fn keys_with_the_bar_above() -> A11yNode {
    serde_json::from_str(include_str!("fixtures/keys-with-the-bar-above.json"))
        .expect("the fixture is a tree")
}

fn first<'a>(n: &'a A11yNode, want: &dyn Fn(&A11yNode) -> bool) -> Option<&'a A11yNode> {
    if want(n) {
        return Some(n);
    }
    n.children.iter().find_map(|c| first(c, want))
}

fn first_mut<'a>(
    n: &'a mut A11yNode,
    want: &dyn Fn(&A11yNode) -> bool,
) -> Option<&'a mut A11yNode> {
    if want(n) {
        return Some(n);
    }
    n.children.iter_mut().find_map(|c| first_mut(c, want))
}

fn labelled(label: &'static str) -> impl Fn(&A11yNode) -> bool {
    move |n| n.label.as_deref() == Some(label)
}

const ASK: &str = "fixture-ask-notifications";

fn the_ask(n: &A11yNode) -> bool {
    n.identifier.as_deref() == Some(ASK)
}

/// `(x, y)` on the fixture's screen, from a point normalized to it.
fn on_screen(p: (f64, f64)) -> (f64, f64) {
    (p.0 * 402.0, p.1 * 874.0)
}

fn inside(p: (f64, f64), b: Rect) -> bool {
    p.0 >= b.x && p.0 < b.x + b.w && p.1 >= b.y && p.1 < b.y + b.h
}

#[test]
fn a_button_between_the_keys_and_the_row_above_them_is_under_the_keyboard() {
    let tree = keys_with_the_bar_above();
    let ask = first(&tree, &the_ask).expect("the ask button is in the fixture");
    match touch_point(&tree, ask).expect("resolves") {
        Touchable::Covered(covers) => {
            assert_eq!(covers.len(), 1, "{covers:?}");
            assert_eq!(covers[0].what, Covering::Keyboard, "{covers:?}");
            // all of it that shows: the button wholly inside the keyboard's extent
            assert_eq!(covers[0].rect, ask.bounds, "{covers:?}");
        }
        Touchable::At(x, y) => panic!(
            "aimed at {:?}, in the row above the keys",
            on_screen((x, y))
        ),
    }
}

#[test]
fn a_suggestion_in_the_row_above_the_keys_is_not_under_its_own_keyboard() {
    let tree = keys_with_the_bar_above();
    let the = first(&tree, &labelled("The")).expect("the suggestion is in the fixture");
    let p = on_screen(at(touch_point(&tree, the).expect("resolves")));
    assert!(inside(p, the.bounds), "{p:?} is not in {:?}", the.bounds);
}

#[test]
fn a_key_is_not_under_its_own_keyboard_in_a_real_tree() {
    let tree = keys_with_the_bar_above();
    let q = first(&tree, &labelled("Q")).expect("the key is in the fixture");
    let p = on_screen(at(touch_point(&tree, q).expect("resolves")));
    assert!(inside(p, q.bounds), "{p:?} is not in {:?}", q.bounds);
}

#[test]
fn a_button_partly_above_the_row_over_the_keys_is_touched_above_it() {
    // moved up to 530..572: its centre (551) is in the row above
    // the keys, and the part above that row (530..546) is what shows
    let mut tree = keys_with_the_bar_above();
    let ask = first_mut(&mut tree, &the_ask).expect("the ask button is in the fixture");
    ask.bounds.y = 530.0;
    ask.visible_bounds = Some(ask.bounds);
    let ask = first(&tree, &the_ask).expect("still there");
    let p = on_screen(at(touch_point(&tree, ask).expect("resolves")));
    assert!(p.1 < 546.0, "{p:?} is in the row above the keys");
    assert!(inside(p, ask.bounds), "{p:?} is not in {:?}", ask.bounds);
}

#[test]
fn on_android_a_target_under_where_the_keyboards_window_takes_touches_is_covered() {
    let mut tree = android(
        node("field", r(0.0, 1600.0, 1080.0, 124.0), vec![]),
        Some(20),
        Some(2),
    );
    let mut ime = window(
        WindowKind::InputMethod,
        "com.google.android.inputmethod.latin",
        Some(10),
        r(0.0, 136.0, 1080.0, 2204.0),
        vec![],
    );
    ime.window.as_mut().expect("a window").touchable = Some(r(0.0, 1500.0, 1080.0, 840.0));
    tree.children.insert(1, ime);
    let field = &tree.children[2].children[0];
    match touch_point(&tree, field).expect("resolves") {
        Touchable::Covered(covers) => {
            assert_eq!(covers.len(), 1, "{covers:?}");
            match &covers[0].what {
                Covering::Window(w) => assert_eq!(w.kind, WindowKind::InputMethod, "{w:?}"),
                other => panic!("covered by the wrong thing: {other:?}"),
            }
        }
        Touchable::At(x, y) => panic!("aimed at ({x}, {y}) on the keys"),
    }
}
