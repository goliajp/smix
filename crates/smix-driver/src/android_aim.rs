//! Where an Android act aims: the point, the box, and the tree read.

use std::time::Duration;

use smix_error::FailureCode;
use smix_host_coord_resolver::{
    HostResolveError, Touchable, resolve_to_norm_coord, touch_point, touch_point_inside,
    touch_point_through_elements,
};
use smix_runner_client::IncludeScope;
use smix_runner_wire::typed::{Tapped, words_of};
use smix_screen::{A11yNode, Rect, field_value};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_selector_resolver::resolve_selector;

use super::AndroidDriver;
use crate::container_inputs::{ContainerInputs, counts_as_field};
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
    pub(crate) inputs: ContainerInputs,
}

struct FieldGeometry {
    screen: Rect,
    bounds: Rect,
    child: Option<Rect>,
    root: Option<Rect>,
    identity: Option<Tapped>,
    count: Count,
    inputs: ContainerInputs,
}

impl FieldGeometry {
    fn rect(&self) -> FocusRect {
        normalised(&self.screen, &self.bounds)
    }

    fn aim(self, point: (f64, f64)) -> FieldAim {
        let frame = &self.screen;
        let field_box = normalised(frame, self.child.as_ref().unwrap_or(&self.bounds));
        FieldAim {
            point,
            rect: self.rect(),
            field_box,
            field_root: self.root.as_ref().map(|root| normalised(frame, root)),
            identity: self.identity,
            shared: self.count.name_is_shared(),
            withheld: self.count.names_no_field(),
            inputs: self.inputs.tapped_at(point),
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
    let ((nx, ny, _), geometry) =
        aimed_with(&tree, selector, fill_reaches, fill_geometry).ok()??;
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
    let ((nx, ny, _), geometry, _) = resolve_with(
        driver,
        selector,
        include,
        look_for,
        fill_reaches,
        fill_geometry,
        // a fill's miss keeps its code whatever the screen held
        (|_, tree, sel| crate::element_not_found(tree, sel), true),
    )
    .await?;
    Ok(geometry.aim((nx, ny)))
}

// a wrapper can name a field even when the wrapper's centre hits a label
fn fill_geometry(tree: &A11yNode, named: &A11yNode) -> FieldGeometry {
    let field = field_to_tap(tree, named);
    let child = (!std::ptr::eq(field, named)).then_some(field.bounds);
    let words = words_of(
        named.text.as_deref(),
        named.role,
        field_value(named),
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
        inputs: ContainerInputs::of(tree, named),
        identity,
    }
}

/// Where a touch meant for an element reaches it.
type Reaches = for<'a> fn(&'a A11yNode, &A11yNode) -> Result<Touchable<'a>, HostResolveError>;

/// Where a fill taps `named`. What its own window draws over the field only
/// chooses the part of it to tap: an app may lay a layer over a field and
/// pass the focus on, and the check of the focus after the tap decides.
fn fill_reaches<'a>(
    tree: &'a A11yNode,
    named: &A11yNode,
) -> Result<Touchable<'a>, HostResolveError> {
    let field = field_to_tap(tree, named);
    let reached = touch_point_inside(tree, named, field);
    if crate::aim::under_its_own_window(&reached) {
        return touch_point_through_elements(tree, field);
    }
    reached
}

/// The one field a wrapper holds, else the element itself; and the wrapper
/// where that field has no part on the screen, as a hidden one does that the
/// app focuses from the row around it.
fn field_to_tap<'t>(tree: &A11yNode, named: &'t A11yNode) -> &'t A11yNode {
    if counts_as_field(named) {
        return named;
    }
    sole_text_field(named)
        .filter(|field| touch_point(tree, field).is_ok())
        .unwrap_or(named)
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
        if counts_as_field(n) {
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
/// the point was computed from. `runner_checks` says the touch will be sent
/// with its target.
pub(super) async fn resolve_aimed(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
    look_for: Duration,
    runner_checks: bool,
) -> Result<crate::Aimed, ExpectationFailure> {
    let ((nx, ny, aimed), (), read_by) =
        // an optional tap skips what is not there, so a screen that was not
        // read must not say so
        resolve_with(
            driver,
            selector,
            include,
            look_for,
            touch_point,
            |_, _| (),
            (crate::absence::missed, runner_checks),
        )
        .await?;
    Ok((nx, ny, aimed, read_by))
}

fn aimed_with<T>(
    tree: &A11yNode,
    selector: &Selector,
    reaches: Reaches,
    extras: impl Fn(&A11yNode, &A11yNode) -> T,
) -> Result<Option<(crate::settle::Aim, T)>, ExpectationFailure> {
    let Some(node) = resolve_selector(tree, selector) else {
        return Ok(None);
    };
    Ok(crate::aim::aim_where(
        tree,
        selector,
        crate::RunnerFrame::Shown,
        node,
        reaches(tree, node),
    )?
    .map(|aim| (aim, extras(tree, node))))
}

/// What a look that did not find the element fails as, `None` for the app
/// when it is not known.
type Missed = fn(Option<&str>, &A11yNode, &Selector) -> ExpectationFailure;

/// `runner_checks`: the touch is sent with its target, so the runner makes
/// the last of the readings that must agree when it can.
async fn resolve_with<T>(
    driver: &AndroidDriver,
    selector: &Selector,
    include: Option<IncludeScope>,
    look_for: Duration,
    reaches: Reaches,
    extras: impl Fn(&A11yNode, &A11yNode) -> T,
    (missed, runner_checks): (Missed, bool),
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
                let first = match aimed_with(&tree, selector, reaches, &extras) {
                    // a toast or a sheet on its way out is gone in a moment
                    Err(_)
                        if !budget.spent_by(look)
                            && resolve_selector(&tree, selector).is_some_and(|named| {
                                crate::aim::under_its_own_window(&reaches(&tree, named))
                            }) =>
                    {
                        tokio::time::sleep(budget.pause()).await;
                        continue;
                    }
                    first => first?,
                };
                let Some(first) = first else {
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
                    runner_checks && driver.runner().aim_checks().frame(),
                );
                let settled = crate::phases::time(
                    "settle",
                    crate::settle::until_settled_with(
                        (first.0, (first.1, perceived.source)),
                        || async {
                            let t = driver.perceive(include).await?;
                            Ok(match aimed_with(&t.root, selector, reaches, &extras)? {
                                Some((aim, data)) => Ok((aim, (data, t.source))),
                                None => Err(Box::new(missed(
                                    driver.runner().target_bundle_id(),
                                    &t.root,
                                    selector,
                                ))),
                            })
                        },
                        ppp,
                        crate::settle::POLL,
                        wait,
                    ),
                )
                .await;
                // covered while it settled: the next first look says by what
                if settled
                    .as_ref()
                    .is_err_and(|e| e.code == FailureCode::NotVisible)
                    && !budget.spent_by(look)
                {
                    tokio::time::sleep(budget.pause()).await;
                    continue;
                }
                let (aim, (data, source)) = settled?;
                return Ok((aim, data, crate::verdict_reader(source)));
            }
            Err(HostResolveError::NotFound) => {
                let app = driver.runner().target_bundle_id();
                if let Some(e) = crate::app_away::check(app, &tree, &mut away) {
                    return Err(e);
                }
                if budget.spent_by(look) {
                    return Err(missed(app, &tree, selector));
                }
                tokio::time::sleep(budget.pause()).await;
                continue;
            }
            Err(e) => {
                let failure = ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!("AndroidDriver: resolve error: {e:?}"),
                    selector: Some(selector.clone()),
                    ..FailureInit::caused_by(unplaced_cause(&e))
                });
                return Err(crate::out_of_reach::unplaced(failure, &e));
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

#[cfg(test)]
mod words_tests {
    use super::fill_geometry;
    use crate::shared_name::tests::{el, field};
    use smix_screen::A11yNode;

    /// The words a fill names the first of `children` by.
    fn words(first: serde_json::Value) -> Option<String> {
        let tree: A11yNode = serde_json::from_value(el("cell", "", "", vec![first])).unwrap();
        fill_geometry(&tree, &tree.children[0])
            .identity
            .and_then(|named| named.text)
    }

    #[test]
    fn a_row_with_a_state_is_still_named_by_its_words() {
        let mut row = el("other", "", "", vec![]);
        row["role"] = serde_json::Value::Null;
        row["text"] = "Wi-Fi".into();
        row["value"] = "On".into();
        assert_eq!(words(row).as_deref(), Some("Wi-Fi"));
        let mut typed = field("", "");
        typed["text"] = "Wi-Fi".into();
        typed["value"] = "Wi-Fi".into();
        assert_eq!(words(typed), None);
    }

    /// Which of the probe's nodes in one container, given as their fields,
    /// the container's name leads a fill to.
    fn field_chosen(fields: &[&str]) -> Option<usize> {
        let nodes: Vec<String> = fields
            .iter()
            .enumerate()
            .map(|(i, said)| {
                let (top, bottom) = (100 * i, 100 * i + 40);
                format!(r#"{{"id":{i},"bounds":[0,{top},100,{bottom}],"children":[],{said}}}"#)
            })
            .collect();
        let tree = smix_screen::probe_tree_to_a11y(&format!(
            r#"{{"screen":[400,800],"roots":[{{"id":9,"bounds":[0,0,400,800],"children":[
                {{"id":8,"testTag":"login","bounds":[0,0,400,600],"children":[{}]}}]}}]}}"#,
            nodes.join(",")
        ))
        .unwrap();
        let geometry = fill_geometry(&tree, &tree.children[0].children[0]);
        geometry.child.map(|child| child.y as usize / 100)
    }

    #[test]
    fn a_container_leads_to_its_field_only_when_it_holds_one_of_any_kind() {
        const PLAIN: &str = r#""editableText":"","inputText":"""#;
        const PASSWORD: &str = r#""editableText":"\u2022\u2022","inputText":"ab""#;
        const PICKER: &str = r#""role":"picker","editableText":"Japan","inputText":"Japan""#;
        const READ_ONLY_PICKER: &str = r#""role":"picker","editableText":"","inputText":"""#;
        const EDIT_TEXT: &str = r#""className":"android.widget.EditText","role":"textField""#;
        const LIST_ONLY: &str = r#""className":"com.google.android.material.textfield.MaterialAutoCompleteTextView","role":"staticText","text":"Japan""#;
        const COMPLETING: &str =
            r#""className":"android.widget.AutoCompleteTextView","role":"staticText""#;
        const CAPTION: &str = r#""text":"Email","stateDescription":"half""#;
        let rows: [(&[&str], Option<usize>); 11] = [
            (&[PLAIN, PASSWORD], None),
            (&[PLAIN, PICKER], None),
            (&[CAPTION, PASSWORD], Some(1)),
            (&[CAPTION, PICKER], Some(1)),
            (&[CAPTION, PLAIN], Some(1)),
            (&[CAPTION], None),
            (&[LIST_ONLY, EDIT_TEXT], Some(1)),
            (&[COMPLETING, EDIT_TEXT], Some(1)),
            (&[COMPLETING, CAPTION], None),
            (&[READ_ONLY_PICKER, PLAIN], None),
            (&[EDIT_TEXT, EDIT_TEXT], None),
        ];
        let chosen: Vec<_> = rows
            .iter()
            .map(|(fields, _)| field_chosen(fields))
            .collect();
        let wanted: Vec<_> = rows.iter().map(|(_, wanted)| *wanted).collect();
        assert_eq!(chosen, wanted);
    }
}
