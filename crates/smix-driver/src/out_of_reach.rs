//! What keeps a touch from an element the screen holds: where it is, or
//! what lies over it, by name where the tree says.

use smix_host_coord_resolver::{HostResolveError, Touchable, touch_point};
use smix_screen::{A11yNode, Rect};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, Untouched, WhyUntouched};
use smix_selector_resolver::{matched_off_screen, resolve_selector};

use crate::aim::describe_cover;
use crate::{RunnerFrame, hit_element};

/// Containers that hold the only elements a touch reaches while they are up.
const MODAL: [&str; 3] = ["alert", "dialog", "sheet"];

/// What `tree` says keeps a touch from `selector`'s element; `None` when it
/// holds no such element, or shows nothing in the way.
#[must_use]
pub fn what_keeps_a_touch_off(tree: &A11yNode, selector: &Selector) -> Option<Untouched> {
    match resolve_selector(tree, selector) {
        Some(node) => of_node(tree, node),
        // what is off the screen is never resolved
        None => is_off_screen(tree, selector).then(|| WhyUntouched::OffScreen.into()),
    }
}

/// Whether `tree` holds `selector`'s element, off the screen.
pub(crate) fn is_off_screen(tree: &A11yNode, selector: &Selector) -> bool {
    !matched_off_screen(tree, selector).is_empty()
}

/// [`what_keeps_a_touch_off`] of `node`, one of `tree`'s.
pub(crate) fn of_node(tree: &A11yNode, node: &A11yNode) -> Option<Untouched> {
    match touch_point(tree, node) {
        Ok(Touchable::Covered(covers)) => {
            let names: Vec<String> = covers.iter().map(describe_cover).collect();
            Some(Untouched::covered_by(names.join(" and ")))
        }
        Err(HostResolveError::EmptyMatchedFrame | HostResolveError::CentroidOutOfFrame { .. }) => {
            Some(WhyUntouched::OffScreen.into())
        }
        Err(HostResolveError::NotFound | HostResolveError::UnknownAppFrame) => None,
        Ok(Touchable::At(..)) => presented_over(tree, node)
            .map(|over| Untouched::covered_by(named(over)))
            .or_else(|| (node.hittable == Some(false)).then(|| WhyUntouched::Covered.into())),
    }
}

/// `failure`, saying why its element was not touched when `e` places it off
/// the screen. A tree without a frame says nothing of where anything is.
pub(crate) fn unplaced(failure: ExpectationFailure, e: &HostResolveError) -> ExpectationFailure {
    match e {
        HostResolveError::NotFound => failure.sent_no_touch(WhyUntouched::NotThere),
        HostResolveError::EmptyMatchedFrame | HostResolveError::CentroidOutOfFrame { .. } => {
            failure.sent_no_touch(WhyUntouched::OffScreen)
        }
        HostResolveError::UnknownAppFrame => failure,
    }
}

fn named(n: &A11yNode) -> String {
    crate::landing::describe_hit(&hit_element(n, RunnerFrame::Whole))
}

/// The layer an iOS window presents over `node`, by the rule its runner
/// marks a node unhittable by: an alert, dialog or sheet `node` is not in,
/// or what a window draws after the child holding `node`, over its middle.
fn presented_over<'a>(tree: &'a A11yNode, node: &A11yNode) -> Option<&'a A11yNode> {
    if node.hittable != Some(false) {
        return None;
    }
    let middle = (
        node.bounds.x + node.bounds.w / 2.0,
        node.bounds.y + node.bounds.h / 2.0,
    );
    let mut stack = vec![tree];
    while let Some(n) = stack.pop() {
        if MODAL.contains(&n.raw_type.as_str()) && !holds(n, node) {
            return Some(n);
        }
        if n.raw_type == "window"
            && let Some(at) = n.children.iter().position(|c| holds(c, node))
            && let Some(over) = n.children[at + 1..]
                .iter()
                .rev()
                .find_map(|later| surface_at(later, tree.bounds, middle))
        {
            return Some(over);
        }
        stack.extend(&n.children);
    }
    None
}

/// The part of `n` that draws at `at`: a container spanning the screen that
/// holds others is a host, and what is in it draws.
fn surface_at(n: &A11yNode, screen: Rect, at: (f64, f64)) -> Option<&A11yNode> {
    let b = n.bounds;
    let spans = b.x <= screen.x + 0.5
        && b.y <= screen.y + 0.5
        && b.x + b.w >= screen.x + screen.w - 0.5
        && b.y + b.h >= screen.y + screen.h - 0.5;
    if spans && !n.children.is_empty() {
        return n
            .children
            .iter()
            .rev()
            .find_map(|c| surface_at(c, screen, at));
    }
    let inside = at.0 >= b.x && at.0 < b.x + b.w && at.1 >= b.y && at.1 < b.y + b.h;
    inside.then_some(n)
}

fn holds(n: &A11yNode, node: &A11yNode) -> bool {
    std::ptr::eq(n, node) || n.children.iter().any(|c| holds(c, node))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use smix_selector::Modifiers;

    fn node(raw: &str, id: &str, [x, y, w, h]: [i32; 4], children: &[Value]) -> Value {
        json!({
            "rawType": raw, "identifier": id, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": x, "y": y, "w": w, "h": h}, "children": children,
        })
    }

    const SCREEN: [i32; 4] = [0, 0, 400, 800];

    fn why(children: &[Value]) -> Option<Untouched> {
        let window = node("window", "", SCREEN, children);
        let tree: A11yNode =
            serde_json::from_value(node("application", "", SCREEN, &[window])).expect("a tree");
        let go = Selector::Id {
            id: "go".into(),
            modifiers: Modifiers::default(),
        };
        what_keeps_a_touch_off(&tree, &go)
    }

    fn button(at: [i32; 4], hittable: Option<bool>) -> Value {
        let mut b = node("button", "go", at, &[]);
        if let Some(h) = hittable {
            b["hittable"] = json!(h);
        }
        node("other", "page", SCREEN, &[b])
    }

    const HERE: [i32; 4] = [100, 600, 200, 40];

    #[test]
    fn what_lies_over_an_element_is_named() {
        let hidden = button(HERE, Some(false));
        let sheet = node("other", "pay-sheet", [0, 400, 400, 400], &[]);
        let host = node("other", "host", SCREEN, std::slice::from_ref(&sheet));
        let elsewhere = node("other", "badge", [0, 0, 40, 40], &[]);
        let alert = node("alert", "confirm", [60, 100, 280, 160], &[]);
        for (over, name) in [
            (vec![sheet], "pay-sheet"),
            (vec![host, elsewhere], "pay-sheet"),
            (vec![alert], "confirm"),
        ] {
            let mut all = vec![hidden.clone()];
            all.extend(over);
            let found = why(&all).expect("it is covered");
            assert_eq!(found.why, WhyUntouched::Covered);
            assert!(
                found.by.as_deref().is_some_and(|b| b.contains(name)),
                "{found:?}"
            );
        }
    }

    #[test]
    fn an_element_the_runner_says_no_touch_reaches_is_covered_by_nobody_known() {
        assert_eq!(
            why(&[button(HERE, Some(false))]),
            Some(WhyUntouched::Covered.into())
        );
    }

    #[test]
    fn an_element_off_the_screen_is_said_to_be_off_it() {
        assert_eq!(
            why(&[button([100, 900, 200, 40], None)]),
            Some(WhyUntouched::OffScreen.into())
        );
    }

    #[test]
    fn nothing_is_said_of_an_element_in_reach_or_absent() {
        assert_eq!(why(&[button(HERE, None)]), None);
        assert_eq!(why(&[node("other", "page", SCREEN, &[])]), None);
    }
}
