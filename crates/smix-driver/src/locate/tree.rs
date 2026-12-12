//! Tree-backed centres for gestures.

use std::time::Duration;

use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_coord};

use super::{
    A11yNode, ExpectationFailure, FailureCode, FailureInit, LocateAs, NotThere, Pass, Places,
    Selector, locate_all, missed,
};

type ResolvedCentre = Result<(f64, f64), HostResolveError>;

/// The centre of a pinch, allowing its app frame to arrive within the bound.
///
/// # Errors
///
/// The same failures as [`super::locate_all_for`], with an unknown app frame
/// reported only when the last look still has none.
pub async fn locate_pinch_for<P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    bound: Duration,
) -> Result<(f64, f64), NotThere> {
    locate_all(p, [target], bound, LocateAs::Pinch)
        .await
        .map(|[at]| at)
}

/// The centre of a pinch over an element in the tree. Fallback layers
/// are resolved in order from the same tree.
///
/// # Errors
///
/// A failed tree read, or `ElementNotFound` with the reason the last tree
/// could not place the target.
pub async fn locate_tree_centre_for<P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    bound: Duration,
) -> Result<(f64, f64), ExpectationFailure> {
    locate_all(p, [target], bound, LocateAs::TreeCentre)
        .await
        .map(|[at]| at)
        .map_err(|e| e.failure)
}

pub(super) async fn tree_centre<P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    tree: &mut Option<A11yNode>,
    last: bool,
) -> Result<Pass, ExpectationFailure> {
    let (_, resolved) = read_centre(p, target, tree).await?;
    match resolved {
        Ok(at) => Ok(Pass::At(at)),
        Err(why) => Ok(missed(last, || {
            ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!("{why:?}"),
                selector: Some(target.clone()),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })
        })),
    }
}

async fn read_centre<'t, P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    tree: &'t mut Option<A11yNode>,
) -> Result<(&'t A11yNode, ResolvedCentre), ExpectationFailure> {
    let read = match tree {
        Some(read) => read,
        None => tree.insert(p.tree().await?),
    };
    // the centre of what shows, so a control cut by its row's edge is
    // reached where it shows
    Ok((read, resolve_to_norm_coord(read, target)))
}

/// The centre of what `target` names in the pass's tree, or that tree
/// when it cannot place the target yet.
pub(super) async fn centre<'t, P: Places + ?Sized>(
    p: &P,
    target: &Selector,
    tree: &'t mut Option<A11yNode>,
) -> Result<Result<(f64, f64), &'t A11yNode>, ExpectationFailure> {
    let (read, resolved) = read_centre(p, target, tree).await?;
    match resolved {
        Err(HostResolveError::UnknownAppFrame) => Err(ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::DriverError),
            message: "locate: tree bounds w/h ≤ 0 (unknown app frame)".into(),
            ..FailureInit::caused_by(smix_error::Cause::Unknown)
        })),
        placed @ (Ok(_)
        | Err(
            HostResolveError::NotFound
            | HostResolveError::EmptyMatchedFrame
            | HostResolveError::CentroidOutOfFrame { .. },
        )) => Ok(placed.map_err(|_| read)),
    }
}
