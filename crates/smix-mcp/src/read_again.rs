//! A stopped app's process can take a moment to leave.

use std::future::Future;

use smix_sdk::looked::{self, Looked};

/// Whether an app that was stopped is still running, read with `running`
/// until it is not, and how long that took.
pub async fn after_a_stop<Fut>(running: impl FnMut() -> Fut) -> Result<Looked<bool>, String>
where
    Fut: Future<Output = Result<bool, String>>,
{
    looked::until(running, |running| !*running).await
}
