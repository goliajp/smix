//! Ending an app: by the device's own tool, or on a physical iPhone or
//! iPad by the runner, which holds the app the session was opened for.
//!
//! The runner reads the app's state back after it ends it. A state read
//! as running is a stop that did not happen and fails; an answer with no
//! state is a stop whose result was not read, which is said and does not
//! fail.

use super::stop_failed;
use crate::lifecycle_read::StopRead;
use crate::*;
use smix_driver::looked::Unverified;
use smix_runner_wire::{ReadOutcome, ReadValue};

/// `XCUIApplication.State.notRunning`, as the runner sends it.
const NOT_RUNNING: u8 = 1;

impl App {
    /// End `bundle_id` on the device. An app that was not running is
    /// ended already.
    ///
    /// On a physical iPhone or iPad devicectl cannot end an app by its
    /// bundle id, so the runner ends the app its session was opened for
    /// and reads the app's state back; any other app is refused by name.
    /// `Ok(Some(note))` when the runner was asked to end the app and gave
    /// no state for it: the note says the stop was not read back.
    pub async fn terminate(&self, bundle_id: &str) -> Result<Option<String>, ExpectationFailure> {
        let udid = self.require_udid()?;
        if !self.is_physical_apple() {
            return self.end_by_device(udid, bundle_id).await;
        }
        let (runner, session_id) = self.phone_session(bundle_id)?;
        let read = stop_through_runner(runner, session_id, bundle_id).await?;
        match read.verdict {
            Ok(()) => Ok(None),
            Err(not) if not.read_outcome() == ReadOutcome::Unread => {
                Ok(Some(format!("stopping {bundle_id}: {}", not.why())))
            }
            Err(not) => Err(stop_failed(bundle_id, &not)),
        }
    }

    /// End `bundle_id` before `launchApp` starts it again, and read the
    /// stop back. A stop read as not done fails the launch; one not read
    /// goes on and says so; a phone with no session for this app launches
    /// it as it is and says how to have it stopped first.
    pub(crate) async fn stop_before_launch(
        &self,
        bundle_id: &str,
    ) -> Result<Option<String>, ExpectationFailure> {
        if self.is_physical_apple()
            && let Err(why) = self.phone_session(bundle_id)
        {
            return Ok(Some(format!(
                "launchApp: {bundle_id} was not stopped before the launch; if it was running it \
                 carries on as it was. {}\nInstead: {}",
                why.message,
                why.hint.unwrap_or_default()
            )));
        }
        let read = self.stop_and_read(bundle_id).await?;
        stop_said(bundle_id, read.verdict)
    }

    /// An Apple device with no simulator behind it: a physical iPhone or
    /// iPad, whose device control is devicectl.
    pub(crate) fn is_physical_apple(&self) -> bool {
        self.device.platform() == smix_driver::Platform::Ios
            && self.device.as_ios_simctl().is_none()
    }

    async fn end_by_device(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<Option<String>, ExpectationFailure> {
        self.device
            .terminate(udid, bundle_id)
            .await
            .map(|()| None)
            .map_err(simctl_to_failure)
    }

    /// The runner and the session id, when the session was opened for
    /// `bundle_id`; otherwise why the runner cannot end it.
    pub(super) fn phone_session(
        &self,
        bundle_id: &str,
    ) -> Result<(&HttpRunnerClient, String), ExpectationFailure> {
        let instead = "open a session first: `smix run` opens one for its `--app`, \
                       `App::open_session` does it from code";
        let runner = self.http_runner_client().ok_or_else(|| {
            refused(
                format!(
                    "stopping {bundle_id} on a physical iPhone or iPad goes through the runner \
                     session, and this driver has no runner"
                ),
                instead.into(),
            )
        })?;
        let (Some(session), Some(app)) = (runner.session_id(), runner.target_bundle_id()) else {
            return Err(refused(
                format!(
                    "stopping {bundle_id} on a physical iPhone or iPad goes through the runner \
                     session, and no session is open for an app"
                ),
                instead.into(),
            ));
        };
        if app != bundle_id {
            return Err(refused(
                format!(
                    "stopping {bundle_id} on a physical iPhone or iPad: devicectl cannot end an \
                     app by its bundle id, and the runner ends only the app its session was \
                     opened for, {app}"
                ),
                format!(
                    "run the steps that stop {bundle_id} in a flow of its own with \
                     `--app {bundle_id}`, or end it on the device"
                ),
            ));
        }
        Ok((runner, session.to_string()))
    }
}

/// Ask the runner to end the session's app and read its state back.
pub(super) async fn stop_through_runner(
    runner: &HttpRunnerClient,
    session_id: String,
    bundle_id: &str,
) -> Result<StopRead, ExpectationFailure> {
    let began = tokio::time::Instant::now();
    let req = smix_runner_client::SessionAppLifecycleRequest {
        session_id,
        ..Default::default()
    };
    let answer = runner.terminate_session_app(&req).await.map_err(|e| {
        smix_driver::runner_call_failure(format!("stopping {bundle_id}: {e}"), None, &e)
    })?;
    let verdict = match (answer.ok, answer.terminal_state) {
        (true, NOT_RUNNING) => Ok(()),
        (false, _) => Err(Unverified::unread(
            "the runner answered ok:false and gave no reason, so the stop was not read back",
        )),
        (true, 0) => Err(Unverified::unread(
            "the runner was asked to end the app and gave no state for it, so the stop was not \
             read back",
        )),
        (true, state) => Err(Unverified::differs(
            smix_error::Cause::Device,
            ReadValue::word(state_name(state)),
            format!(
                "the runner was asked to end the app and then read its state as {}, not \
                 notRunning",
                state_name(state)
            ),
        )),
    };
    Ok(StopRead {
        read_once: verdict.is_ok(),
        verdict,
        read_through: "the runner",
        took: began.elapsed(),
    })
}

/// What a stop read comes to for a caller that says only whether it was
/// read: nothing when it was, a note when it was not read, and the failure
/// when it read otherwise.
fn stop_said(
    bundle_id: &str,
    verdict: Result<(), Unverified>,
) -> Result<Option<String>, ExpectationFailure> {
    match verdict {
        Ok(()) => Ok(None),
        Err(not) if not.read_outcome() == ReadOutcome::Unread => Ok(Some(format!(
            "launchApp: stopping {bundle_id}: {}",
            not.why()
        ))),
        Err(not) => Err(stop_failed(bundle_id, &not)),
    }
}

fn refused(message: String, instead: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        hint: Some(instead),
        ..FailureInit::caused_by(smix_error::Cause::Flow)
    })
}

/// XCTest's name for the raw state the runner sends.
fn state_name(state: u8) -> String {
    match state {
        2 => "runningBackgroundSuspended".into(),
        3 => "runningBackground".into(),
        4 => "runningForeground".into(),
        other => format!("{other}, which XCTest has no name for"),
    }
}
