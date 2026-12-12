//! Where an Android act aims: the point, the box, and the tree read.

use std::time::Duration;

use smix_error::FailureCode;
use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_coord};
use smix_runner_client::IncludeScope;
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use super::AndroidDriver;
use crate::Driver;

/// Host-resolve loop that waits up to the usual bound ([`crate::TargetLook::usual`]) + 250ms poll.
/// Returns viewport-normalized centroid coord. Shared by tap / double_tap
/// / long_press / fill / clear.
/// The element's own box, viewport-normalized, alongside its centre.
///
/// A fill needs the box, not just the point. A field named by the
/// layout around it — a consumer's views carry the contentDescription
/// on the wrapper and nothing on the input — resolves to the wrapper,
/// and the wrapper's centre can sit on a label rather than on the
/// field. What identifies the field is that it lies *inside* what was
/// named.
pub(super) async fn resolve_rect_with_implicit_wait(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
) -> Result<((f64, f64), (f64, f64, f64, f64)), ExpectationFailure> {
    let coord = resolve_with_implicit_wait(driver, selector, include).await?;
    let tree = driver.tree(include).await?;
    let frame = tree.bounds;
    let Some(named) = smix_selector_resolver::resolve_selector(&tree, selector)
        .filter(|_| frame.w > 0.0 && frame.h > 0.0)
    else {
        return Ok((coord, (coord.0, coord.1, 0.0, 0.0)));
    };
    let rect = (
        (named.bounds.x - frame.x) / frame.w,
        (named.bounds.y - frame.y) / frame.h,
        named.bounds.w / frame.w,
        named.bounds.h / frame.h,
    );
    // Aim at the field, not at the middle of what names it. A layout
    // whose contentDescription names the field it wraps has its centre
    // wherever its tallest child is — often a label — and tapping a
    // label focuses nothing, so the fill that followed had no field to
    // type into. If what was named is not itself typeable and holds
    // exactly one thing that is, that is what the caller meant.
    let aim = if named.role == Some(smix_screen::Role::TextField) {
        coord
    } else {
        match sole_text_field(named) {
            Some(field) => (
                (field.bounds.x + field.bounds.w / 2.0 - frame.x) / frame.w,
                (field.bounds.y + field.bounds.h / 2.0 - frame.y) / frame.h,
            ),
            None => coord,
        }
    };
    Ok((aim, rect))
}

/// The one typeable descendant, when there is exactly one.
///
/// Exactly one on purpose: with two, which the caller meant is a guess,
/// and a guess that types into the wrong field is the defect this whole
/// line of work is about. They can name the field itself.
fn sole_text_field(node: &smix_screen::A11yNode) -> Option<&smix_screen::A11yNode> {
    let mut found: Option<&smix_screen::A11yNode> = None;
    let mut stack: Vec<&smix_screen::A11yNode> = node.children.iter().collect();
    while let Some(n) = stack.pop() {
        if n.role == Some(smix_screen::Role::TextField) {
            if found.is_some() {
                return None;
            }
            found = Some(n);
        }
        stack.extend(n.children.iter());
    }
    found
}

pub(super) async fn resolve_with_implicit_wait(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
) -> Result<(f64, f64), ExpectationFailure> {
    resolve_aimed(driver, selector, include, crate::TargetLook::usual())
        .await
        .map(|(nx, ny, _, _)| (nx, ny))
}

/// The point to touch, and the element it is aimed at — read from the
/// same tree, so the element the verdict compares against is the one
/// the point was computed from.
pub(super) async fn resolve_aimed(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
    look_for: Duration,
) -> Result<crate::Aimed, ExpectationFailure> {
    let budget = crate::poll::Budget::new(look_for);
    let began = std::time::Instant::now();
    let mut away = crate::app_away::Away::default();
    let mut entering = crate::system_ui::Entering::default();
    loop {
        let look = budget.look();
        let perceived = driver.perceive(include).await?;
        let read_by = std::sync::Mutex::new(perceived.source);
        let tree = perceived.root;
        match resolve_to_norm_coord(&tree, selector) {
            Ok(_) => {
                // Where a touch reaches it: under an app drawn edge to edge
                // its centre can be under the status bar, which takes it.
                // Read by the same rule as every re-reading below: a target
                // that shows nowhere is not on screen yet.
                let Some(first) = crate::aim_in(&tree, selector, crate::RunnerFrame::Shown)? else {
                    if budget.spent_by(look) {
                        return Err(crate::element_not_found(&tree, selector));
                    }
                    tokio::time::sleep(budget.pause()).await;
                    continue;
                };
                if let Some(wait) = entering.wait(&tree, selector) {
                    tokio::time::sleep(wait).await;
                    continue;
                }
                // Aimed only at a target that has stopped moving (the same
                // wait as iOS). The tree is in pixels.
                let ppp = crate::Driver::pixels_per_point(driver).await?;
                crate::phases::mark("find", began);
                let wait = crate::settle::with_runner_check(
                    driver.settle(),
                    &first,
                    driver.runner().aim_checks().frame(),
                );
                let (nx, ny, aimed) = crate::phases::time(
                    "settle",
                    crate::settle::until_settled(
                        first,
                        || async {
                            let t = driver.perceive(include).await?;
                            *read_by.lock().expect("never poisoned") = t.source;
                            crate::settle_reading(&t.root, selector, crate::RunnerFrame::Shown)
                        },
                        ppp,
                        crate::settle::POLL,
                        wait,
                    ),
                )
                .await?;
                return Ok((
                    nx,
                    ny,
                    aimed,
                    crate::verdict_reader(*read_by.lock().expect("never poisoned")),
                ));
            }
            Err(HostResolveError::NotFound) => {
                let app = driver.runner().target_bundle_id();
                if let Some(e) = crate::app_away::check(app, &tree, &mut away) {
                    return Err(e);
                }
                if budget.spent_by(look) {
                    return Err(crate::element_not_found(&tree, selector));
                }
                tokio::time::sleep(budget.pause()).await;
                continue;
            }
            Err(e) => {
                return Err(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("AndroidDriver: resolve error: {e:?}"),
                    selector: Some(selector.clone()),
                    ..FailureInit::caused_by(unplaced_cause(&e))
                }));
            }
        }
    }
}

/// Whose failure a matched element that could not be placed is. A selector
/// that matches nothing, or an element with no area or off the screen, is
/// the flow's, as an element that is not found is; a tree whose root has
/// no size leaves no evidence of where anything is.
pub(crate) fn unplaced_cause(e: &HostResolveError) -> smix_error::Cause {
    match e {
        HostResolveError::NotFound
        | HostResolveError::EmptyMatchedFrame
        | HostResolveError::CentroidOutOfFrame { .. } => smix_error::Cause::Flow,
        HostResolveError::UnknownAppFrame => smix_error::Cause::Unknown,
    }
}

#[cfg(test)]
mod unplaced_tests {
    use super::*;
    use smix_error::Cause;

    #[test]
    fn an_element_off_the_screen_is_the_flows_and_a_sizeless_tree_is_unknown() {
        let off = HostResolveError::CentroidOutOfFrame { nx: 1.4, ny: 0.5 };
        assert_eq!(unplaced_cause(&off), Cause::Flow);
        assert_eq!(
            unplaced_cause(&HostResolveError::EmptyMatchedFrame),
            Cause::Flow
        );
        assert_eq!(
            unplaced_cause(&HostResolveError::UnknownAppFrame),
            Cause::Unknown
        );
    }
}
