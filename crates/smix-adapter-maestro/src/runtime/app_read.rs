//! What a step comes to once what it did was read back: a read that
//! differs fails the step with the cause it carries, and one that could not
//! be read passes and says so.

use smix_driver::looked::{Differs, Unverified};

use super::*;
use crate::timing::ReadFailed;
use crate::{SettingReadBack, StepRead};

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// The report of `verb` on `app`, whose act read back as `verdict`.
    pub(super) fn read_back_as(
        &mut self,
        verb: &str,
        app: &str,
        verdict: Result<(), Unverified>,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match verdict.map_err(Unverified::into_differs) {
            Ok(()) => Ok(RunStepReport::Read(StepRead { not_verified: None })),
            Err(Ok(differs)) => {
                let message = format!("{verb} {app}: {}", differs.words());
                Err(self.failed_on_read(message, differs, Vec::new()))
            }
            Err(Err(not)) => {
                warnings.push(format!("{verb} {app}: not verified: {}", not.why()));
                Ok(RunStepReport::Read(StepRead {
                    not_verified: Some(not),
                }))
            }
        }
    }

    /// The failure of a step whose act was read back as something other
    /// than asked: whose it is and the value read are the read's, and the
    /// read, with the settings the step set, is kept for the step's records.
    pub(super) fn failed_on_read(
        &mut self,
        message: String,
        differs: Differs,
        rows: Vec<SettingReadBack>,
    ) -> RunError {
        let mut failure = ExpectationFailure::new(FailureInit {
            code: Some(FailureCode::AssertionFailed),
            message,
            ..FailureInit::caused_by(differs.whose())
        });
        failure.read = Some(differs.read().clone());
        self.read_failed = Some(ReadFailed {
            read: Some(differs.into()),
            rows,
        });
        RunError::Sdk(failure)
    }
}
