//! Waiting on a call that may be cancelled.

use std::sync::Arc;

use super::{CancelToken, DriveError};

/// Run `fut`, giving up if `token` is cancelled first.
pub(super) async fn until_cancelled<T, E>(
    token: Option<Arc<CancelToken>>,
    fut: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, DriveError>
where
    DriveError: From<E>,
{
    match token {
        None => fut.await.map_err(DriveError::from),
        Some(token) => {
            tokio::select! {
                // Cancellation wins a tie: a caller who has said stop is not
                // interested in an answer that arrived at the same moment.
                biased;
                () = token.inner.cancelled() => Err(DriveError::Cancelled),
                result = fut => result.map_err(DriveError::from),
            }
        }
    }
}
