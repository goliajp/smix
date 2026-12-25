//! Places looked for as long as any element is:
//! the two ends of a swipe inside a box, the centre a pinch is about.

use std::future::Future;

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
    look_until_placed(|| async { Ok(place(&Through(app).tree().await?)) }).await
}

async fn look_until_placed<T, E, F>(
    mut read: impl FnMut() -> F,
) -> Result<Result<T, E>, ExpectationFailure>
where
    F: Future<Output = Result<Result<T, E>, ExpectationFailure>>,
{
    let budget = smix_driver::poll::Budget::new(smix_driver::TargetLook::usual());
    loop {
        let look = budget.look();
        let placed = read().await?;
        if placed.is_ok() || budget.spent_by(look) {
            return Ok(placed);
        }
        tokio::time::sleep(budget.pause()).await;
    }
}

/// The two ends of `swipe: { over: .. }`, as shares of the screen.
///
/// Both come from one reading. Resolving twice could put the endpoints
/// in different boxes if the element moved between reads.
pub(crate) async fn swipe_ends<A: AppLike + ?Sized>(
    app: &A,
    over: &Selector,
    from: (f64, f64),
    to: (f64, f64),
) -> Result<((f64, f64), (f64, f64)), ExpectationFailure> {
    let placed = if let Selector::OcrText {
        ocr_text, locales, ..
    } = over
    {
        look_until_placed(|| async {
            let read = app.find_by_text_ocr(ocr_text, locales).await?;
            let frame = match smix_driver::ocr::one_place(read, ocr_text) {
                Ok(frame) => frame.ok_or(None),
                Err(several) => Err(Some(several)),
            };
            Ok(frame.map(|frame| {
                let at = |share: (f64, f64)| {
                    (frame.nx + frame.w * share.0, frame.ny + frame.h * share.1)
                };
                (at(from), at(to))
            }))
        })
        .await?
        .map(Ok)
        .or_else(|several| several.map_or(Ok(Err(HostResolveError::NotFound)), Err))?
    } else {
        in_tree(app, |tree| {
            Ok((
                resolve_to_norm_point_in_box(tree, over, from)?,
                resolve_to_norm_point_in_box(tree, over, to)?,
            ))
        })
        .await?
    };
    placed.map_err(|e| {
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
