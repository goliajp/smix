//! Where an Android act aims: the point, the box, and the tree read.

use std::time::Duration;

use smix_error::FailureCode;
use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_coord};
use smix_runner_client::IncludeScope;
use smix_runner_wire::typed::{Tapped, words_of};
use smix_screen::{A11yNode, Rect, Role};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_selector_resolver::resolve_selector;

use super::AndroidDriver;
use crate::shared_name::{Count, NameWithheld};

pub(crate) type FocusRect = (f64, f64, f64, f64);

pub(crate) struct FieldAim {
    pub(crate) point: (f64, f64),
    pub(crate) rect: FocusRect,
    /// the box of the field the tap is for: the one field a wrapper holds,
    /// else the element itself
    pub(crate) field_box: FocusRect,
    /// the box of the root of the window the field is in, from the same read
    pub(crate) field_root: Option<FocusRect>,
    pub(crate) identity: Option<Tapped>,
    /// what names the element names another one too
    pub(crate) shared: bool,
    /// it names no field either, so `identity` and `rect` are not sent
    pub(crate) withheld: Option<NameWithheld>,
}

struct FieldGeometry {
    screen: Rect,
    bounds: Rect,
    child: Option<Rect>,
    root: Option<Rect>,
    identity: Option<Tapped>,
    count: Count,
}

impl FieldGeometry {
    fn rect(&self) -> FocusRect {
        normalised(&self.screen, &self.bounds)
    }

    /// The aim at `point`, or in the one field a wrapper holds.
    fn aim(self, point: (f64, f64)) -> FieldAim {
        let frame = &self.screen;
        let field_box = normalised(frame, self.child.as_ref().unwrap_or(&self.bounds));
        let point = self.child.map_or(point, |field| {
            (
                (field.x + field.w / 2.0 - frame.x) / frame.w,
                (field.y + field.h / 2.0 - frame.y) / frame.h,
            )
        });
        FieldAim {
            point,
            rect: self.rect(),
            field_box,
            field_root: self.root.as_ref().map(|root| normalised(frame, root)),
            identity: self.identity,
            shared: self.count.name_is_shared(),
            withheld: self.count.names_no_field(),
        }
    }
}

fn normalised(frame: &Rect, bounds: &Rect) -> FocusRect {
    (
        (bounds.x - frame.x) / frame.w,
        (bounds.y - frame.y) / frame.h,
        bounds.w / frame.w,
        bounds.h / frame.h,
    )
}

/// Where a tap would be aimed in one more reading of the tree, and what names
/// the element now. `None` when that reading could not be made or does not place it.
pub(super) async fn place_now(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
) -> Option<FieldAim> {
    let tree = driver.perceive(include).await.ok()?.root;
    let ((nx, ny, _), geometry) = aimed_with(&tree, selector, fill_geometry).ok()??;
    Some(geometry.aim((nx, ny)))
}

/// The element's own box, viewport-normalized, alongside its centre, once
/// the element is there: looked for for `look_for`, zero being one look.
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
    look_for: Duration,
) -> Result<FieldAim, ExpectationFailure> {
    let ((nx, ny, _), geometry, _) =
        resolve_with(driver, selector, include, look_for, fill_geometry).await?;
    Ok(geometry.aim((nx, ny)))
}

// a wrapper can name a field even when the wrapper's centre hits a label
fn fill_geometry(tree: &A11yNode, named: &A11yNode) -> FieldGeometry {
    let child = if named.role == Some(Role::TextField) {
        None
    } else {
        sole_text_field(named).map(|field| field.bounds)
    };
    let words = words_of(
        named.text.as_deref(),
        named.role,
        named.value.as_deref(),
        named.placeholder_value.as_deref(),
    );
    let identity = Tapped::of(
        named.identifier.as_deref().unwrap_or_default(),
        named.label.as_deref().unwrap_or_default(),
        words,
    );
    FieldGeometry {
        screen: tree.bounds,
        bounds: named.bounds,
        child,
        root: crate::android_note_root::window_root(tree, named),
        count: Count::of(tree, named, identity.as_ref()),
        identity,
    }
}

/// The one typeable descendant, when there is exactly one.
///
/// Exactly one on purpose: with two, which the caller meant is a guess,
/// and a guess that types into the wrong field is the defect this whole
/// line of work is about. They can name the field itself.
fn sole_text_field(node: &A11yNode) -> Option<&A11yNode> {
    let mut found: Option<&A11yNode> = None;
    let mut stack: Vec<&A11yNode> = node.children.iter().collect();
    while let Some(n) = stack.pop() {
        if n.role == Some(Role::TextField) {
            if found.is_some() {
                return None;
            }
            found = Some(n);
        }
        stack.extend(n.children.iter());
    }
    found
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
    let ((nx, ny, aimed), (), read_by) =
        resolve_with(driver, selector, include, look_for, |_, _| ()).await?;
    Ok((nx, ny, aimed, read_by))
}

fn aimed_with<T>(
    tree: &A11yNode,
    selector: &Selector,
    extras: impl Fn(&A11yNode, &A11yNode) -> T,
) -> Result<Option<(crate::settle::Aim, T)>, ExpectationFailure> {
    let Some(node) = resolve_selector(tree, selector) else {
        return Ok(None);
    };
    Ok(
        crate::aim::aim_at_node(tree, selector, crate::RunnerFrame::Shown, node)?
            .map(|aim| (aim, extras(tree, node))),
    )
}

async fn resolve_with<T>(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
    look_for: Duration,
    extras: impl Fn(&A11yNode, &A11yNode) -> T,
) -> Result<(crate::settle::Aim, T, smix_runner_wire::TreeReader), ExpectationFailure> {
    let budget = crate::poll::Budget::new(look_for);
    let began = std::time::Instant::now();
    let mut away = crate::app_away::Away::default();
    let mut entering = crate::system_ui::Entering::default();
    loop {
        let look = budget.look();
        let perceived = driver.perceive(include).await?;
        let tree = perceived.root;
        match resolve_to_norm_coord(&tree, selector) {
            Ok(_) => {
                // Where a touch reaches it: under an app drawn edge to edge
                // its centre can be under the status bar, which takes it.
                // Read by the same rule as every re-reading below: a target
                // that shows nowhere is not on screen yet.
                let Some(first) = aimed_with(&tree, selector, &extras)? else {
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
                    driver.runner().aim_checks().frame(),
                );
                let (aim, (data, source)) = crate::phases::time(
                    "settle",
                    crate::settle::until_settled_with(
                        (first.0, (first.1, perceived.source)),
                        || async {
                            let t = driver.perceive(include).await?;
                            Ok(match aimed_with(&t.root, selector, &extras)? {
                                Some((aim, data)) => Ok((aim, (data, t.source))),
                                None => Err(Box::new(crate::element_not_found(&t.root, selector))),
                            })
                        },
                        ppp,
                        crate::settle::POLL,
                        wait,
                    ),
                )
                .await?;
                return Ok((aim, data, crate::verdict_reader(source)));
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
