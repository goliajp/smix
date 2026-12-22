//! What is drawn over a field chooses where a fill taps it and never whether:
//! an app may lay a layer over its field and pass the focus on, so the
//! runner's check of the focus decides. The field is the one inside a wrapper
//! that carries the name, or the wrapper where that field shows nowhere.

use serde_json::Value;
use smix_driver::Platform;
use smix_error::FailureCode;
use smix_screen::{A11yNode, Rect};

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count};
use crate::a_shared_name_is_looked_for_again::{fill, label};
use crate::shared_name_runner::{Scene, element, input, runner_of};

const TAP: &str = "/tap-at-norm-coord";
const FIELD: [f64; 4] = [200.0, 610.0, 150.0, 40.0];

fn drawn(order: u32, mut n: A11yNode) -> A11yNode {
    n.drawing_order = Some(order);
    n
}

/// A bar that takes touches, drawn second.
fn bar(at: [f64; 4]) -> A11yNode {
    let mut n = drawn(2, element("android.view.View", "bar", "", at, vec![]));
    n.takes_touches = Some(true);
    n
}

/// A field that carries its own name, and `over` after it.
fn named(over: A11yNode) -> Vec<A11yNode> {
    vec![drawn(1, input("two", "", "Pears", FIELD)), over]
}

/// A frame that carries the name around the one field, and `over` after it.
fn wrapped(over: A11yNode) -> Vec<A11yNode> {
    let field = input("two", "", "", FIELD);
    let at = [40.0, 600.0, 320.0, 60.0];
    vec![
        drawn(1, element("group", "", "Pears", at, vec![field])),
        over,
    ]
}

/// Where the fill's one tap went, in the tree's units.
async fn tapped(shows: Vec<A11yNode>) -> (f64, f64) {
    let (r, values) = runner_of(Scene::still(Platform::Android, shows, "two"));
    fill(Platform::Android, &r, &label("Pears"))
        .await
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(values.lock().unwrap()["two"], "abcdef");
    let requests = asked(&r);
    assert_eq!(count(&requests, TAP), 1, "{requests:?}");
    let sent = &requests.iter().find(|(p, _)| p == TAP).expect("a tap").1;
    let at = |v: &Value| v.as_f64().expect("a coordinate");
    (
        (at(&sent["nx"]) * 400.0).round(),
        (at(&sent["ny"]) * 800.0).round(),
    )
}

const CENTRE: (f64, f64) = (275.0, 630.0);

/// Over the whole field, the field named by itself.
fn covered() -> Vec<A11yNode> {
    named(bar([0.0, 600.0, 400.0, 60.0]))
}

/// Over the whole field, and not over the left of the wrapper that names it.
fn covered_in_a_wrapper() -> Vec<A11yNode> {
    wrapped(bar([190.0, 600.0, 210.0, 60.0]))
}

#[tokio::test]
async fn a_covered_field_is_tapped_at_its_centre() {
    assert_eq!(tapped(covered()).await, CENTRE);
    assert_eq!(tapped(covered_in_a_wrapper()).await, CENTRE);
}

/// The layer kept the focus from it: nothing is typed anywhere.
#[tokio::test]
async fn a_covered_field_that_took_no_focus_is_not_typed_into() {
    for mut shows in [covered(), covered_in_a_wrapper()] {
        shows.push(input("one", "", "Apples", [40.0, 300.0, 300.0, 40.0]));
        let (r, values) = runner_of(Scene::still(Platform::Android, shows, "one"));
        let e = fill(Platform::Android, &r, &label("Pears"))
            .await
            .expect_err("typed into the field that had the focus");
        assert_ne!(e.code, FailureCode::NotVisible, "{}", e.message);
        assert_eq!(count(&asked(&r), TAP), 1, "{:?}", asked(&r));
        assert!(values.lock().unwrap().is_empty());
    }
}

/// A row the app focuses a hidden field from: the row itself is tapped, where
/// it shows.
#[tokio::test]
async fn a_wrapper_whose_field_shows_nowhere_is_tapped() {
    let nowhere = |x, y| Rect {
        x,
        y,
        w: 0.0,
        h: 0.0,
    };
    let sizeless = input("two", "", "", [40.0, 600.0, 0.0, 0.0]);
    let mut hidden = input("two", "", "", FIELD);
    hidden.visible_bounds = Some(nowhere(200.0, 610.0));
    for field in [sizeless, hidden] {
        let row = |over: Option<A11yNode>| {
            let at = [40.0, 600.0, 320.0, 60.0];
            let mut row = element("group", "", "Pears", at, vec![field.clone()]);
            row.takes_touches = Some(true);
            let mut shows = vec![drawn(1, row)];
            shows.extend(over);
            shows
        };
        assert_eq!(tapped(row(None)).await, (200.0, 630.0));
        // the bar is over the right of the row, its centre among it
        let bar = bar([140.0, 600.0, 260.0, 60.0]);
        assert_eq!(tapped(row(Some(bar))).await, (90.0, 630.0));
    }
}

#[tokio::test]
async fn a_partly_covered_field_inside_a_wrapper_is_tapped_where_it_shows() {
    // over the right 100 of the field's 150, its centre among them
    let shows = wrapped(bar([250.0, 600.0, 150.0, 60.0]));
    assert_eq!(tapped(shows).await, (225.0, 630.0));
}

/// What covers the rest of the wrapper is not over the field.
#[tokio::test]
async fn a_field_that_shows_inside_a_covered_wrapper_is_tapped() {
    let shows = wrapped(bar([0.0, 600.0, 200.0, 60.0]));
    assert_eq!(tapped(shows).await, (275.0, 630.0));
}

/// A layer inside the wrapper is part of what the flow named: a touch there
/// lands in it, and an app gives its field the focus from such a layer.
#[tokio::test]
async fn a_layer_inside_the_wrapper_is_tapped() {
    let children = vec![
        drawn(1, input("two", "", "", FIELD)),
        bar([40.0, 600.0, 320.0, 60.0]),
    ];
    let at = [40.0, 600.0, 320.0, 60.0];
    let shows = vec![element("group", "", "Pears", at, children)];
    assert_eq!(tapped(shows).await, (275.0, 630.0));
}
