//! One reading of where to touch a target.

use smix_error::FailureCode;
use smix_host_coord_resolver::{Cover, Covering, HostResolveError, Touchable, touch_point};
use smix_screen::{A11yNode, WindowKind, screen_facts};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, Untouched, WhyUntouched};
use smix_selector_resolver::resolve_selector;

use crate::{HitElement, settle};

/// Which frame of an element the runner on the other side of a touch
/// reads, so the frame the host sends with the touch is comparable to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunnerFrame {
    /// The element's whole frame (iOS): the snapshot the runner reads
    /// before the touch is not cut to scrolling containers; this side cuts
    /// its own copy of the tree.
    Whole,
    /// The part of it that shows, where the tree says (Android): an element
    /// out past the screen's edge is read by the runner as the part on it.
    Shown,
}

/// The element a touch is aimed at, described by the frame the runner
/// reads, before the touch and in what the touch reached.
///
/// Either frame sent to the other runner reads as moved every time. An
/// Android control past the screen's edge has a whole frame wider than
/// what shows. An iOS filter chip 44 high in a horizontal scroll view 36
/// high was cut to 36 here and found 44 high by the runner.
pub(crate) fn hit_element(n: &A11yNode, frame: RunnerFrame) -> HitElement {
    let b = match frame {
        RunnerFrame::Whole => n.bounds,
        RunnerFrame::Shown => n.visible_bounds.unwrap_or(n.bounds),
    };
    HitElement {
        identifier: n.identifier.clone().unwrap_or_default(),
        label: n.label.clone().unwrap_or_default(),
        frame: (b.x, b.y, b.w, b.h),
        behind: false,
    }
}

/// One reading of where `selector` is in `tree`: the point a touch reaches
/// it at and the element, or `None` when it is not there.
///
/// The point is its centre unless something over it takes the touch
/// there; then it is the middle of the largest part nothing is over (see
/// [`touch_point`]).
///
/// # Errors
///
/// `NOT_VISIBLE`, naming what covers it, when every part of it that
/// shows is under something that would take the touch.
pub(crate) fn aim_in(
    tree: &A11yNode,
    selector: &Selector,
    frame: RunnerFrame,
) -> Result<Option<settle::Aim>, ExpectationFailure> {
    let Some(node) = resolve_selector(tree, selector) else {
        return Ok(None);
    };
    aim_at_node(tree, selector, frame, node)
}

pub(crate) fn aim_at_node(
    tree: &A11yNode,
    selector: &Selector,
    frame: RunnerFrame,
    node: &A11yNode,
) -> Result<Option<settle::Aim>, ExpectationFailure> {
    aim_where(tree, selector, frame, node, touch_point(tree, node))
}

/// Aimed at `node`, with the touch where `reached` says one reaches it.
pub(crate) fn aim_where(
    tree: &A11yNode,
    selector: &Selector,
    frame: RunnerFrame,
    node: &A11yNode,
    reached: Result<Touchable<'_>, HostResolveError>,
) -> Result<Option<settle::Aim>, ExpectationFailure> {
    match reached {
        Ok(Touchable::At(nx, ny)) => Ok(Some((nx, ny, hit_element(node, frame)))),
        Ok(Touchable::Covered(covers)) => Err(covered(tree, selector, &covers)),
        Err(_) => Ok(None),
    }
}

/// Whether an element of the target's own window is among what covers it.
pub(crate) fn under_its_own_window(reached: &Result<Touchable<'_>, HostResolveError>) -> bool {
    matches!(
        reached,
        Ok(Touchable::Covered(covers))
            if covers.iter().any(|c| matches!(c.what, Covering::Element(_)))
    )
}

/// One settle reading of `tree`: where the target is, or the failure for
/// an element this screen does not have.
pub(crate) fn settle_reading(
    tree: &A11yNode,
    selector: &Selector,
    frame: RunnerFrame,
) -> Result<settle::Reading, ExpectationFailure> {
    Ok(match aim_in(tree, selector, frame)? {
        Some(aim) => settle::Reading::At(aim),
        None => settle::Reading::Gone(Box::new(element_not_found(tree, selector))),
    })
}

fn covered(tree: &A11yNode, selector: &Selector, covers: &[Cover<'_>]) -> ExpectationFailure {
    let names: Vec<String> = covers.iter().map(describe_cover).collect();
    ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::NotVisible),
            message: format!(
                "{} is under {} wherever it shows, so a touch on it would go there instead; \
                 nothing was touched",
                describe_selector(selector),
                names.join(" and ")
            ),
            selector: Some(selector.clone()),
            hint: Some(
                "scroll it clear of what covers it, or close or wait out that first \
                 (`hideKeyboard` for the keyboard)"
                    .into(),
            ),
            ..FailureInit::caused_by(FailureCode::NotVisible.usual_cause())
        }
        .with_screen(screen_facts(tree, 10)),
    )
    .sent_no_touch(Untouched::covered_by(names.join(" and ")))
}

pub(crate) fn describe_cover(c: &Cover<'_>) -> String {
    let what = match &c.what {
        Covering::Keyboard => "the keyboard".to_owned(),
        Covering::StatusBar => "the status bar".to_owned(),
        Covering::Element(n) => crate::landing::describe_hit(&hit_element(n, RunnerFrame::Shown)),
        Covering::Window(w) => {
            let kind = match w.kind {
                WindowKind::Application => "app",
                WindowKind::InputMethod => "keyboard",
                WindowKind::System => "system",
                WindowKind::Other => "overlay",
            };
            match &w.package {
                Some(p) => format!("{p}'s {kind} window"),
                None => format!("a {kind} window"),
            }
        }
    };
    let r = c.rect;
    format!("{what} ({},{} {}×{})", r.x, r.y, r.w, r.h)
}

/// `ELEMENT_NOT_FOUND` for `selector` on `tree`, with what was on screen
/// and the near misses — the shape every "not found" takes.
pub(crate) fn element_not_found(tree: &A11yNode, selector: &Selector) -> ExpectationFailure {
    let screen = screen_facts(tree, 10);
    let suggestions = suggestions_for(tree, selector);
    let why = if resolve_selector(tree, selector).is_some()
        || crate::out_of_reach::is_off_screen(tree, selector)
    {
        WhyUntouched::OffScreen
    } else {
        WhyUntouched::NotThere
    };
    ExpectationFailure::new(
        FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!("element not found: {}", describe_selector(selector)),
            selector: Some(selector.clone()),
            suggestions,
            hint: Some(not_found_hint(tree, selector)),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        }
        .with_screen(screen),
    )
    .sent_no_touch(why)
}

/// What to do about a miss: an element the tree holds off screen is
/// scrolled to, not looked for under another name.
fn not_found_hint(tree: &A11yNode, selector: &Selector) -> String {
    let off = smix_selector_resolver::matched_off_screen(tree, selector);
    let Some(first) = off.first() else {
        return "matched 0 nodes in the current a11y tree; check selector or wait for the screen to settle"
            .into();
    };
    let b = &first.bounds;
    let s = &tree.bounds;
    format!(
        "matched {} node(s) in the a11y tree, all off screen or scrolled out of \
         their list — the first at x={:.0} y={:.0} {:.0}x{:.0}, the screen \
         {:.0}x{:.0}; scroll it into view first (`scrollUntilVisible`)",
        off.len(),
        b.x,
        b.y,
        b.w,
        b.h,
        s.w,
        s.h
    )
}

/// Near misses for `selector`, from every element on screen rather than
/// the first few a failure lists: a row further down was never offered.
pub(crate) fn suggestions_for(tree: &A11yNode, selector: &Selector) -> Vec<String> {
    let pool = smix_screen::collect_visible_summaries(tree, usize::MAX);
    smix_selector_resolver::failure::suggestions_for(
        crate::miss_target::asked(selector).as_ref(),
        &pool,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_selector::{Modifiers, Pattern};

    /// A screen of `n` labelled rows, the last one the one looked for.
    fn rows(n: usize) -> A11yNode {
        let row = |i: usize, label: &str| {
            serde_json::json!({
                "rawType": "staticText", "elementTypeRaw": 48, "label": label,
                "enabled": true, "selected": false, "hasFocus": false, "visible": true,
                "bounds": {"x": 0.0, "y": i as f64 * 40.0, "w": 390.0, "h": 40.0}
            })
        };
        let mut children: Vec<_> = (0..n - 1).map(|i| row(i, &format!("Row {i}"))).collect();
        children.push(row(n - 1, "Sign in on Apple Watch"));
        serde_json::from_value(serde_json::json!({
            "rawType": "application", "label": "Fixture", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 390.0, "h": 844.0}, "children": children
        }))
        .expect("a screen")
    }

    fn text(t: &str) -> Selector {
        Selector::Text {
            text: Pattern::text(t),
            modifiers: Modifiers::default(),
        }
    }

    #[test]
    fn a_miss_offers_a_near_name_from_anywhere_on_the_screen() {
        let f = element_not_found(&rows(18), &text("Sign in on Apple Wach"));
        assert!(
            f.suggestions
                .iter()
                .any(|s| s.contains("Sign in on Apple Watch")),
            "the 18th row is not offered: {:?}",
            f.suggestions
        );
    }

    #[test]
    fn a_miss_lists_every_piece_of_text_on_the_screen() {
        let f = element_not_found(&rows(18), &text("Log out"));
        let named: Vec<_> = f
            .visible_elements
            .iter()
            .filter_map(|e| e.name.as_deref())
            .collect();
        assert!(named.contains(&"Sign in on Apple Watch"), "{named:?}");
        assert!(named.contains(&"Row 16"), "{named:?}");
    }

    /// A consumer's filter chip, measured on iOS 26: 44 high in a
    /// horizontal scroll view 36 high, cut to the scroll view on this side.
    fn chip_in_a_short_scroller() -> A11yNode {
        let mut t: A11yNode = serde_json::from_value(serde_json::json!({
            "rawType": "application", "elementTypeRaw": 2, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0},
            "children": [{
                "rawType": "scrollView", "elementTypeRaw": 46, "enabled": true,
                "selected": false, "hasFocus": false, "visible": true,
                "bounds": {"x": 0.0, "y": 118.0, "w": 402.0, "h": 36.0},
                "children": [{
                    "rawType": "button", "elementTypeRaw": 9, "enabled": true,
                    "selected": false, "hasFocus": false, "visible": true,
                    "identifier": "chip-connection-offline", "label": "Offline",
                    "bounds": {"x": 277.0, "y": 114.0, "w": 71.0, "h": 44.0}
                }]
            }]
        }))
        .expect("a screen");
        smix_screen::clip_to_scrollers(&mut t);
        t
    }

    #[test]
    fn an_ios_target_is_sent_by_its_whole_frame_as_the_runner_reads_it() {
        let t = chip_in_a_short_scroller();
        let (_, ny, hit) = aim_in(&t, &text("Offline"), RunnerFrame::Whole)
            .expect("no failure")
            .expect("aimed");
        assert_eq!(hit.frame, (277.0, 114.0, 71.0, 44.0));
        // the touch still goes to the part that shows
        assert!((ny - 136.0 / 874.0).abs() < 1e-9, "{ny}");
    }

    #[test]
    fn an_aim_carries_the_resolved_nodes_identifier_and_frame() {
        let tree = chip_in_a_short_scroller();
        let (_, _, hit) = aim_in(&tree, &text("Offline"), RunnerFrame::Whole)
            .expect("no failure")
            .expect("aimed");
        assert_eq!(
            (hit.identifier.as_str(), hit.frame),
            ("chip-connection-offline", (277.0, 114.0, 71.0, 44.0))
        );
    }

    #[test]
    fn an_android_target_is_sent_by_the_part_that_shows() {
        // a consumer's docked button: 178 wide at x 980 on a 1080-wide screen
        let mut n = chip_in_a_short_scroller().children[0].children[0].clone();
        n.bounds = smix_screen::Rect {
            x: 980.0,
            y: 1955.0,
            w: 178.0,
            h: 178.0,
        };
        n.visible_bounds = Some(smix_screen::Rect {
            x: 980.0,
            y: 1955.0,
            w: 100.0,
            h: 178.0,
        });
        assert_eq!(
            hit_element(&n, RunnerFrame::Shown).frame,
            (980.0, 1955.0, 100.0, 178.0)
        );
        // a reader that says nothing of what shows: the frame
        n.visible_bounds = None;
        assert_eq!(
            hit_element(&n, RunnerFrame::Shown).frame,
            (980.0, 1955.0, 178.0, 178.0)
        );
    }
}
