//! What a call that drives the runner fails with, and how each failure is
//! built.

use std::sync::Arc;

use smix_driver::binding::BindingFailure;

use super::{CancelToken, SmixSession, until_cancelled};

/// What can go wrong driving the runner.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum DriveError {
    /// The runner could not be reached, or answered with a failure.
    ///
    /// The field is `detail`, not `message`: uniffi's Kotlin bindings make an
    /// error variant's fields into properties, and a `message` property
    /// collides with `Throwable.message` — the generated Kotlin does not
    /// compile.
    #[error("{detail}")]
    Transport {
        /// What the transport reported, verbatim.
        detail: String,
        /// The failure code the CLI gives the same error (`DRIVER_ERROR`,
        /// `ELEMENT_NOT_FOUND`, …); `None` for a value refused before any
        /// request.
        code: Option<String>,
        /// Whose failure it is: `smix`, `app`, `server`, `host`, `device`,
        /// `flow` or `unknown`: the CLI's `cause`, under another name
        /// because Kotlin's `Throwable.cause` takes that one.
        whose: String,
        /// What to do next, when the error says.
        hint: Option<String>,
    },
    /// The caller cancelled the call before the runner answered.
    #[error("cancelled")]
    Cancelled,
}

impl From<BindingFailure> for DriveError {
    fn from(failure: BindingFailure) -> Self {
        DriveError::Transport {
            detail: failure.message,
            code: Some(failure.code.as_str().to_string()),
            whose: failure.cause.as_str().to_string(),
            hint: failure.hint,
        }
    }
}

/// A value the caller passed that is refused before any request.
pub(super) fn refused(detail: String) -> DriveError {
    DriveError::Transport {
        detail,
        code: None,
        whose: "flow".to_string(),
        hint: None,
    }
}

/// A runner's answer this side could not write out again as JSON.
pub(super) fn unencoded(detail: String) -> DriveError {
    BindingFailure::unencoded(detail).into()
}

impl SmixSession {
    /// `sent`, or the failure its error is, ended early by `cancel`.
    pub(super) async fn told<T: Send>(
        &self,
        cancel: Option<Arc<CancelToken>>,
        sent: impl std::future::Future<Output = Result<T, smix_driver::binding::RunnerTransportError>>,
    ) -> Result<T, DriveError> {
        let driver = self.session.driver();
        until_cancelled(cancel, async { driver.told(sent.await).await }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a value refused before any request has no code; an answer
    /// this side could not encode has the code the CLI gives an error of
    /// smix's own.
    #[test]
    fn only_a_value_refused_before_any_request_has_no_code() {
        let read = |e: DriveError| match e {
            DriveError::Transport { code, whose, .. } => (code, whose),
            DriveError::Cancelled => panic!("a transport failure"),
        };
        let (code, whose) = read(unencoded("could not encode the tree: x".into()));
        assert_eq!(code.as_deref(), Some("DRIVER_ERROR"));
        assert_eq!(whose, "smix");
        let (code, whose) = read(refused("not a key".into()));
        assert_eq!(code, None);
        assert_eq!(whose, "flow");
    }
}
