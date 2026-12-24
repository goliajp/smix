//! `anchored:` — a point at an offset from an anchor's centre.
//!
//! `dx` and `dy` are fractions of the screen's width and height. The point
//! used to be clamped to the screen's edge, so an offset written in pixels
//! (`dy: 119`) or in anchor heights (`dy: 1.12`) touched the bottom edge
//! and reported success; a consumer found both touching nothing.

use smix_error::{Cause, FailureCode};
use smix_screen::A11yNode;
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, WhyUntouched};
use smix_selector_resolver::{matched_off_screen, resolve_selector};

/// The point `(dx, dy)` from the anchor's centre, or why there is none:
/// a point off the screen is not touched at the edge instead.
pub fn anchored_point(anchor: (f64, f64), dx: f64, dy: f64) -> Result<(f64, f64), String> {
    let (nx, ny) = (anchor.0 + dx, anchor.1 + dy);
    if (0.0..=1.0).contains(&nx) && (0.0..=1.0).contains(&ny) {
        return Ok((nx, ny));
    }
    Err(format!(
        "anchored: the anchor's centre is at ({:.3}, {:.3}) of the screen, and dx {dx}, \
         dy {dy} put the point at ({nx:.3}, {ny:.3}), which is off the screen — nothing \
         was touched. dx and dy are fractions of the screen's width and height \
         (dy: 0.05 is 5% of its height below the anchor), not pixels or anchor sizes.",
        anchor.0, anchor.1
    ))
}

/// [`anchored_point`] as a failure: a refused point is `NotVisible`, the
/// flow's own mistake, naming `target`.
///
/// # Errors
///
/// When `(dx, dy)` from the anchor's centre is off the screen.
pub fn point(
    anchor: (f64, f64),
    dx: f64,
    dy: f64,
    target: &Selector,
) -> Result<(f64, f64), ExpectationFailure> {
    anchored_point(anchor, dx, dy).map_err(|message| {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::NotVisible),
            message,
            selector: Some(target.clone()),
            ..FailureInit::caused_by(Cause::Flow)
        })
        .sent_no_touch(WhyUntouched::OffScreen)
    })
}

/// `read` gave no centre of `anchor`, the one `target` is placed from.
pub(crate) fn missing(read: &A11yNode, target: &Selector, anchor: &Selector) -> ExpectationFailure {
    let why = crate::what_keeps_a_touch_off(read, anchor)
        .unwrap_or_else(|| WhyUntouched::NotThere.into());
    let (how, hint) = if why.why != WhyUntouched::OffScreen {
        ("not found", None)
    } else if resolve_selector(read, anchor).is_some() {
        let further = "the place is measured from the anchor's centre, and that is off the \
                       screen: scroll the anchor further in first";
        ("with its centre off the screen", Some(further.into()))
    } else if !drawn_off_screen(read, anchor) {
        let other = "the anchor is in the tree with no size, so nothing is placed from it: name \
                     an element that is drawn";
        ("without a size", Some(other.into()))
    } else {
        let scroll = "the anchor is in the tree and off the screen: scroll it into view first";
        ("off the screen", Some(scroll.into()))
    };
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("anchor {how} ({})", describe_selector(anchor)),
        selector: Some(target.clone()),
        hint,
        ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
    })
    .sent_no_touch(why)
}

/// Whether an element `anchor` names has a size and is off the screen: in any
/// layer of a `fallback:`, since scrolling any of them in gives a place.
fn drawn_off_screen(read: &A11yNode, anchor: &Selector) -> bool {
    if let Selector::Fallback { fallback } = anchor {
        return fallback.iter().any(|layer| drawn_off_screen(read, layer));
    }
    matched_off_screen(read, anchor)
        .iter()
        .any(|n| n.bounds.w > 0.0 && n.bounds.h > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(
        id: &str,
        [x, y, w, h]: [i32; 4],
        children: Vec<serde_json::Value>,
    ) -> serde_json::Value {
        serde_json::json!({
            "rawType": "other", "identifier": id, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": x, "y": y, "w": w, "h": h}, "children": children,
        })
    }

    #[test]
    fn an_offset_is_a_fraction_of_the_screen() {
        let (nx, ny) = anchored_point((0.5, 0.42), 0.0, 0.05).unwrap();
        assert!((nx - 0.5).abs() < 1e-9 && (ny - 0.47).abs() < 1e-9);
    }

    #[test]
    fn the_edges_are_on_the_screen() {
        assert_eq!(anchored_point((0.5, 0.5), 0.5, -0.5), Ok((1.0, 0.0)));
    }

    // The consumer's two tries: anchor heights and pixels.
    #[test]
    fn a_point_off_the_screen_is_refused_not_clamped() {
        for dy in [1.12, 119.0] {
            let e = anchored_point((0.5, 0.42), 0.0, dy).unwrap_err();
            assert!(
                e.contains("off the screen") && e.contains("nothing was touched"),
                "{e}"
            );
        }
        assert!(anchored_point((0.1, 0.5), -0.2, 0.0).is_err());
    }

    #[test]
    fn an_anchor_gives_no_place_for_a_reason_that_is_said() {
        let anchor: Selector = serde_json::from_value(serde_json::json!({ "id": "a" })).unwrap();
        for (at, said, advice) in [
            (vec![], "anchor not found (", ""),
            (
                vec![[100, 900, 200, 40]],
                "anchor off the screen (",
                "scroll",
            ),
            (
                vec![[100, 300, 200, 0]],
                "anchor without a size (",
                "no size",
            ),
            (
                vec![[100, 300, 200, 0], [100, 900, 200, 40]],
                "anchor off the screen (",
                "scroll",
            ),
            (
                vec![[350, 300, 100, 40]],
                "anchor with its centre off the screen (",
                "further in",
            ),
            (
                vec![[100, 300, 200, 0], [350, 300, 100, 40]],
                "anchor with its centre off the screen (",
                "further in",
            ),
        ] {
            let held = at.into_iter().map(|at| node("a", at, vec![])).collect();
            let tree = serde_json::from_value(node("", [0, 0, 400, 800], held)).unwrap();
            let failure = missing(&tree, &anchor, &anchor);
            assert!(failure.message.starts_with(said), "{}", failure.message);
            assert!(failure.hint.unwrap_or_default().contains(advice), "{said}");
        }
    }

    #[test]
    fn a_fallback_anchor_is_without_a_size_only_when_no_layer_has_one() {
        let anchor: Selector = serde_json::from_value(
            serde_json::json!({ "fallback": [{ "id": "a" }, { "id": "b" }] }),
        )
        .unwrap();
        for (b, said) in [
            ([100, 900, 200, 40], "anchor off the screen ("),
            ([100, 900, 0, 40], "anchor without a size ("),
        ] {
            let held = vec![node("a", [100, 300, 200, 0], vec![]), node("b", b, vec![])];
            let tree = serde_json::from_value(node("", [0, 0, 400, 800], held)).unwrap();
            let failure = missing(&tree, &anchor, &anchor);
            assert!(failure.message.starts_with(said), "{}", failure.message);
        }
    }
}
