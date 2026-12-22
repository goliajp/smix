//! A view drawn after an element, in the same window, takes the touches
//! where it lies over it: the tree says the drawing order of siblings and
//! which nodes act on a touch.

use serde_json::{Value, json};
use smix_host_coord_resolver::{Touchable, touch_point};
use smix_screen::{A11yNode, Rect};

fn view(id: &str, order: Option<u32>, at: [f64; 4], children: &[Value]) -> Value {
    let [x, y, w, h] = at;
    let mut n = json!({
        "rawType": "android.view.View", "identifier": id,
        "bounds": {"x": x, "y": y, "w": w, "h": h},
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": children,
    });
    if let Some(order) = order {
        n["drawingOrder"] = json!(order);
    }
    n
}

fn taking(mut n: Value) -> Value {
    n["takesTouches"] = json!(true);
    n
}

fn screen(children: &[Value]) -> A11yNode {
    serde_json::from_value(view("root", None, [0.0, 0.0, 1000.0, 2000.0], children))
        .expect("a tree")
}

fn node<'a>(n: &'a A11yNode, id: &str) -> Option<&'a A11yNode> {
    if n.identifier.as_deref() == Some(id) {
        return Some(n);
    }
    n.children.iter().find_map(|c| node(c, id))
}

/// Where a touch reaches `target`, in the tree's units, or what covers it:
/// each cover's identifier and rectangle.
fn aim(tree: &A11yNode) -> Result<(f64, f64), Vec<String>> {
    let target = node(tree, "target").expect("the target is in the tree");
    match touch_point(tree, target).expect("the target is on the screen") {
        Touchable::At(x, y) => Ok((x * 1000.0, y * 2000.0)),
        Touchable::Covered(covers) => Err(covers.iter().map(|c| format!("{c:?}")).collect()),
    }
}

const TARGET: [f64; 4] = [100.0, 100.0, 200.0, 100.0];
const CENTRE: Result<(f64, f64), Vec<String>> = Ok((200.0, 150.0));
const OVER: [f64; 4] = [0.0, 50.0, 1000.0, 400.0];

/// One cover, and that it is the node of this identifier.
fn covered_by(tree: &A11yNode, id: &str) {
    let covers = aim(tree).expect_err("a target with nothing of it showing was aimed at");
    assert_eq!(covers.len(), 1, "{covers:?}");
    assert!(covers[0].contains(&format!("{id:?}")), "{covers:?}");
}

#[test]
fn a_target_under_a_later_sibling_that_takes_touches_is_covered() {
    covered_by(
        &screen(&[
            view("target", Some(1), TARGET, &[]),
            taking(view("sheet", Some(2), OVER, &[])),
        ]),
        "sheet",
    );
    // the order drawn, not the order listed
    covered_by(
        &screen(&[
            taking(view("sheet", Some(2), OVER, &[])),
            view("target", Some(1), TARGET, &[]),
        ]),
        "sheet",
    );
}

#[test]
fn a_sibling_drawn_before_or_at_the_same_place_covers_nothing() {
    for order in [1, 2] {
        let tree = screen(&[
            view("target", Some(2), TARGET, &[]),
            taking(view("sheet", Some(order), OVER, &[])),
        ]);
        assert_eq!(aim(&tree), CENTRE, "order {order}");
    }
}

#[test]
fn a_sibling_that_does_not_say_it_takes_touches_covers_nothing() {
    let silent = view("layer", Some(2), OVER, &[]);
    let mut through = silent.clone();
    through["takesTouches"] = json!(false);
    for layer in [silent, through] {
        let tree = screen(&[view("target", Some(1), TARGET, &[]), layer]);
        assert_eq!(aim(&tree), CENTRE);
    }
}

/// An older runner sends no order: the tree is read as it always was.
#[test]
fn a_tree_without_the_order_is_read_as_before() {
    for (target, sheet) in [(None, None), (Some(1), None), (None, Some(2))] {
        let tree = screen(&[
            view("target", target, TARGET, &[]),
            taking(view("sheet", sheet, OVER, &[])),
        ]);
        assert_eq!(aim(&tree), CENTRE, "{target:?} {sheet:?}");
    }
}

/// Two nodes that share no parent are ordered where their paths part: by
/// the two children of the nearest node that holds both.
#[test]
fn nodes_deeper_down_are_ordered_where_their_paths_part() {
    let page = |order| {
        view(
            "page",
            Some(order),
            [0.0, 0.0, 1000.0, 2000.0],
            &[view("target", Some(9), TARGET, &[])],
        )
    };
    let dialog = |order| {
        view(
            "dialog",
            Some(order),
            [0.0, 0.0, 1000.0, 2000.0],
            &[taking(view("scrim", Some(1), OVER, &[]))],
        )
    };
    covered_by(&screen(&[page(1), dialog(2)]), "scrim");
    // nine is higher than one, and says nothing of nodes under other parents
    assert_eq!(aim(&screen(&[page(2), dialog(1)])), CENTRE);
}

/// What is inside the target, or holds it, is not over it.
#[test]
fn a_child_and_a_parent_cover_nothing() {
    let child = taking(view("child", Some(5), TARGET, &[]));
    let target = view("target", Some(1), TARGET, &[child]);
    let parent = taking(view("card", Some(7), OVER, &[target]));
    assert_eq!(aim(&screen(&[parent])), CENTRE);
}

#[test]
fn a_target_partly_covered_is_touched_where_it_shows() {
    // the sibling lies over the lower 80 of the target's 100
    let tree = screen(&[
        view("target", Some(1), TARGET, &[]),
        taking(view("toast", Some(2), [0.0, 120.0, 1000.0, 200.0], &[])),
    ]);
    assert_eq!(aim(&tree), Ok((200.0, 110.0)));
}

#[test]
fn two_siblings_that_cover_it_between_them_are_both_named() {
    let tree = screen(&[
        view("target", Some(1), TARGET, &[]),
        taking(view("left", Some(2), [0.0, 100.0, 200.0, 100.0], &[])),
        taking(view("right", Some(3), [200.0, 100.0, 200.0, 100.0], &[])),
    ]);
    let covers = aim(&tree).expect_err("nothing of it shows");
    assert_eq!(covers.len(), 2, "{covers:?}");
}

/// The part of the cover that shows is what is over the target.
#[test]
fn a_cover_scrolled_away_covers_nothing() {
    let mut sheet = taking(view("sheet", Some(2), OVER, &[]));
    sheet["visibleBounds"] = json!(Rect {
        x: 0.0,
        y: 300.0,
        w: 1000.0,
        h: 150.0
    });
    let tree = screen(&[view("target", Some(1), TARGET, &[]), sheet]);
    assert_eq!(aim(&tree), CENTRE);
}

/// What the rule that judges a landing calls the target is not over it: by
/// identifier, else by label, else two unnamed nodes in one place.
#[test]
fn a_layer_that_is_the_target_covers_nothing() {
    let unnamed = |mut n: Value| {
        n.as_object_mut().expect("a node").remove("identifier");
        n
    };
    let layer = |id, at| taking(view(id, Some(2), at, &[]));
    let mut labelled = unnamed(layer("", OVER));
    labelled["label"] = json!("Due date");
    let mut target = view("target", Some(1), TARGET, &[]);
    target["label"] = json!("Due date");
    for same in [layer("target", OVER), labelled] {
        let tree = screen(&[target.clone(), same]);
        assert_eq!(aim(&tree), CENTRE);
    }

    let [x, y, w, h] = TARGET;
    let over = |at| {
        let text = unnamed(view("", Some(1), TARGET, &[]));
        let tree = screen(&[text, unnamed(layer("", at))]);
        let node = &tree.children[0];
        matches!(
            touch_point(&tree, node).expect("on the screen"),
            Touchable::Covered(_)
        )
    };
    assert!(!over([x - 1.0, y, w + 1.0, h + 1.0]));
    assert!(over([x - 2.0, y, w + 2.0, h]));
}

/// A touch inside an element that is the target by that rule has landed.
#[test]
fn what_takes_touches_inside_the_target_s_namesake_covers_nothing() {
    let icon = taking(view("icon", Some(1), OVER, &[]));
    let tree = screen(&[
        view("target", Some(1), TARGET, &[]),
        view("target", Some(2), OVER, std::slice::from_ref(&icon)),
    ]);
    assert_eq!(aim(&tree), CENTRE);

    let mut later = icon;
    later["drawingOrder"] = json!(2);
    let row = [view("target", Some(1), TARGET, &[]), later];
    let tree = screen(&[view("target", Some(1), OVER, &row)]);
    let inner = &tree.children[0].children[0];
    let aimed = touch_point(&tree, inner).expect("on the screen");
    assert_eq!(aimed, Touchable::At(0.2, 0.075));
}
