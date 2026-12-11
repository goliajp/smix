//! The touches a driver and a session share, failing as a [`Rejection`].

use smix_driver::binding::{BindingDriver, BindingFailure};
use smix_driver::tv_swipe::swipe_refusal_for;
use smix_input::tv_swipe::SwipeEntry;

use crate::rejection::Rejection;

/// A swipe's failure: a television's refusal names the key press to write.
pub(crate) async fn swiped(
    driver: &BindingDriver,
    from: (f64, f64),
    to: (f64, f64),
) -> Result<(), Rejection> {
    match driver.swipe_at_norm_coord(from, to).await {
        Ok(()) => Ok(()),
        Err(e) => Err(driver
            .failure(swipe_refusal_for(e, SwipeEntry::Node, from, to))
            .await
            .into()),
    }
}

pub(crate) async fn tap(driver: &BindingDriver, nx: f64, ny: f64) -> Result<String, Rejection> {
    let (_, hit) = driver
        .tap_at_norm_coord(nx, ny)
        .await
        .map_err(|e| Rejection::from(BindingFailure::from(e)))?;
    serde_json::to_string(&hit).map_err(Rejection::unencoded)
}
