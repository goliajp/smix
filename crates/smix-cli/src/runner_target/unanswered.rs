//! A phone's screen asked of its runner, with a runner that is not there
//! said the way every other command says it.

use crate::CliError;
use crate::outcome::Failure;
use smix_capsule::runner::ScreenshotError;
use smix_error::{Cause, FailureCode};

/// Whether a failure's sentence says no runner answered on the port the
/// command dialled. A failure reaches the exit as its sentence, the runner
/// client's included, so this is where the one cause of it is written:
/// nothing listens on a port of the machine smix runs on, and neither the
/// device nor the app was asked anything.
pub(crate) fn said_by(error: &str) -> bool {
    error.contains(smix_runner_client::NEVER_ANSWERED)
}

/// Whose failure it is when no runner answered.
pub(crate) const CAUSE: Cause = Cause::Host;

/// The screen of the phone whose runner is on `port`.
pub(crate) fn phone_screen(port: u16) -> Result<Vec<u8>, CliError> {
    smix_capsule::runner::screenshot(port).map_err(|e| match e {
        // nothing listens on that port of this machine. The sentence starts
        // as the runner client's does: the exit code is read from it
        ScreenshotError::NoRunner { .. } => {
            let said = format!(
                "{} http://127.0.0.1:{port}: {e}",
                smix_runner_client::NEVER_ANSWERED
            );
            CliError::Failed {
                failure: Box::new(Failure::said(CAUSE, FailureCode::DriverError, said.clone())),
                said,
            }
        }
        ScreenshotError::Refused { .. }
        | ScreenshotError::Empty
        | ScreenshotError::Truncated(_) => CliError::Other(e.to_string()),
    })
}
