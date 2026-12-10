//! Whether a tap's tree and its touch agree on where things are.

use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::{IosDriver, TapSpaceVerdict, decide_tap_outcome};

impl IosDriver {
    /// Stop before a tap that cannot land where the tree says.
    ///
    /// A runner without `/coordinate-space` answers nothing and this
    /// returns `Ok(())`: those runners drive apps correctly, and
    /// failing them for the absence of a check would be the check
    /// causing the outage it exists to prevent.
    pub(crate) async fn refuse_if_spaces_disagree(&self) -> Result<(), ExpectationFailure> {
        // A transport error here is not this check's business — the tap
        // itself is about to hit the same transport and will report it
        // in its own terms.
        if self.runner.aim_checks().space() {
            return Ok(());
        }
        let Ok(Some(space)) = self.runner.coordinate_space(0.5, 0.5).await else {
            return Ok(());
        };
        match decide_tap_outcome(&space) {
            TapSpaceVerdict::Proceed => Ok(()),
            TapSpaceVerdict::Refuse { message } => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::CoordinateSpaceMismatch),
                message,
                ..FailureInit::caused_by(FailureCode::CoordinateSpaceMismatch.usual_cause())
            })),
        }
    }
}

/// The refusal for a touch the runner did not send because its point would
/// be read in another space than the tree's: the same words as when the
/// host asked first.
pub(crate) fn spaces_refusal(space: &smix_runner_wire::CoordinateSpace) -> ExpectationFailure {
    let message = match decide_tap_outcome(space) {
        TapSpaceVerdict::Refuse { message } => message,
        TapSpaceVerdict::Proceed => format!(
            "the runner did not send the touch, saying its point would be read in another \
             space than the tree's, and the fields it sent say the spaces agree: {space:?}"
        ),
    };
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::CoordinateSpaceMismatch),
        message,
        ..FailureInit::caused_by(FailureCode::CoordinateSpaceMismatch.usual_cause())
    })
}
