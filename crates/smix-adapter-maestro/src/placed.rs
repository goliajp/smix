//! Places read from the tree alone, looked for as long as any element is:
//! the two ends of a swipe inside a box, the centre a pinch is about.

use smix_driver::Places;
use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_point_in_box};
use smix_sdk::{A11yNode, ExpectationFailure, FailureCode, FailureInit, Selector};

use crate::drag::Through;
use crate::runtime::AppLike;

/// What `place` reads from the tree, one tree a look, looked for until the
/// usual bound is spent; then why the last tree did not place it. A tree
/// that cannot be read is the outer failure, at once.
pub(crate) async fn in_tree<A: AppLike + ?Sized, T>(
    app: &A,
    place: impl Fn(&A11yNode) -> Result<T, HostResolveError>,
) -> Result<Result<T, HostResolveError>, ExpectationFailure> {
    let budget = smix_driver::poll::Budget::new(smix_driver::TargetLook::usual());
    loop {
        let look = budget.look();
        let placed = place(&Through(app).tree().await?);
        if placed.is_ok() || budget.spent_by(look) {
            return Ok(placed);
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// The two ends of `swipe: { over: .. }`, as shares of the screen.
///
/// Both come from one reading of the tree. Resolving twice would let the
/// element move between them and swipe from one place to somewhere else's
/// four fifths.
pub(crate) async fn swipe_ends<A: AppLike + ?Sized>(
    app: &A,
    over: &Selector,
    from: (f64, f64),
    to: (f64, f64),
) -> Result<((f64, f64), (f64, f64)), ExpectationFailure> {
    in_tree(app, |tree| {
        Ok((
            resolve_to_norm_point_in_box(tree, over, from)?,
            resolve_to_norm_point_in_box(tree, over, to)?,
        ))
    })
    .await?
    // Not a fall back to shares of the screen. That is the form this one
    // exists to replace, and silently swiping across the middle of the
    // display instead would do something the flow did not ask for and
    // report it as done.
    .map_err(|e| {
        ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::ElementNotFound),
            message: format!("swipe over {}: {e:?}", smix_sdk::describe_selector(over)),
            selector: Some(over.clone()),
            hint: Some(
                "`over:` swipes between two points inside the named element's box, so it \
                 needs that box. If the element has no accessibility identity to name, \
                 `swipe: { from, to }` takes shares of the screen instead — that is the \
                 form `over:` exists to let you stop using."
                    .into(),
            ),
            ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
        })
    })
}
