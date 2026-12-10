use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ios_driver::keyboard_record::{KeyboardRecord, MachineRecord};
use crate::key_route::{KeyAsked, KeyRoute, SentAs, is_device_button, refusal, route};
use crate::*;
use smix_runner_client::{
    Focus, FocusedElement, KeyboardDevice, KeyboardState, RunnerTransportError,
};
use smix_simctl::keyboard::Chord;

/// The host's side of a simulator's hardware keyboard.
#[async_trait::async_trait]
pub trait HostKeys: Send + Sync {
    /// Press `chord` on the booted simulator `udid`.
    async fn press(&self, udid: &str, chord: &Chord) -> Result<(), String>;
}

/// SimulatorKit's HID client, as Simulator.app sends the Mac's keys.
pub(crate) struct SimulatorKeys;

#[async_trait::async_trait]
impl HostKeys for SimulatorKeys {
    async fn press(&self, udid: &str, chord: &Chord) -> Result<(), String> {
        smix_simctl::keyboard::press(udid, std::slice::from_ref(chord)).await
    }
}

/// The keyboard state after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterKey {
    /// Nobody asked: no state was read before the key either, or the
    /// caller reads nothing around a key.
    NotAsked,
    /// What the runner answered.
    Read(KeyboardState),
    /// The key was sent and the read after it failed: why. The key is not
    /// sent again for it.
    Unread(String),
}

/// What a key press came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPressed {
    /// How the key was sent.
    pub sent_as: SentAs,
    /// The keyboard state read before the key; `None` for a device
    /// button, which does not depend on it, and for a runner that reports
    /// none.
    pub before: Option<KeyboardState>,
    /// The keyboard state after the key.
    pub after: AfterKey,
    /// Whether a hardware keyboard was set on for this simulator through
    /// smix: what the key was routed by, beside what the device reports.
    /// False on a physical device and where no keyboard state was read.
    pub hardware_keyboard_set: bool,
}

/// Whether `a` and `b` are one element: by identifier where both have one,
/// so a label that changed on it is no other element.
fn same_element(a: &FocusedElement, b: &FocusedElement) -> bool {
    if !a.identifier.is_empty() && !b.identifier.is_empty() {
        a.identifier == b.identifier
    } else {
        a == b
    }
}

fn unread(when: &str) -> String {
    format!(
        "the focused element could not be read {when} the key (the read was skipped, the app \
         was not in front, or its elements could not be read), so whether the key moved the \
         focus is not known"
    )
}

impl KeyPressed {
    /// The state read after the key, where one was.
    #[must_use]
    pub fn after_state(&self) -> Option<&KeyboardState> {
        match &self.after {
            AfterKey::Read(state) => Some(state),
            AfterKey::NotAsked | AfterKey::Unread(_) => None,
        }
    }

    /// Whether the focused element is another one after the key: the one
    /// thing read around a key. `None` where no keyboard state was asked
    /// for around it; `Err` says focus stayed, and on what, or that it
    /// could not be read before or after.
    #[must_use]
    pub fn focus_moved(&self) -> Option<Result<(), String>> {
        let before = self.before.as_ref()?;
        let after = match &self.after {
            AfterKey::NotAsked => return None,
            AfterKey::Unread(why) => {
                return Some(Err(format!(
                    "the key was sent, and the keyboard state could not be read after it: {why}"
                )));
            }
            AfterKey::Read(after) => after,
        };
        if !before.focus_read {
            return Some(Err(unread("before")));
        }
        if !after.focus_read {
            return Some(Err(unread("after")));
        }
        let Some(same) = stayed(before, after) else {
            return Some(Ok(()));
        };
        // the read after a key is made again for the bound while it is the same
        let stayed = crate::looked::for_the_bound(format_args!(
            "the focused element is the same before and after the key ({same})"
        ));
        Some(Err(format!(
            "{stayed}; what else the key did is the app's state"
        )))
    }
}

/// What has the focus in both reads when it is the same thing, both of
/// them having read it.
fn stayed(before: &KeyboardState, after: &KeyboardState) -> Option<String> {
    if !before.focus_read || !after.focus_read {
        return None;
    }
    match (&before.focused, &after.focused) {
        (Some(a), Some(b)) if same_element(a, b) => Some(b.to_string()),
        (None, None) => Some("nothing is focused".into()),
        (Some(_), Some(_)) | (Some(_), None) | (None, Some(_)) => None,
    }
}

/// Why a key press did not come to a [`KeyPressed`].
pub(crate) enum KeyFailure {
    /// The runner call failed.
    Runner(RunnerTransportError),
    /// The key was not pressed: whose failure that is, and the sentence.
    NotPressed(smix_error::Cause, String),
}

impl From<RunnerTransportError> for KeyFailure {
    fn from(e: RunnerTransportError) -> Self {
        KeyFailure::Runner(e)
    }
}

pub(crate) fn not_pressed(cause: smix_error::Cause, message: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..FailureInit::caused_by(cause)
    })
}

/// A record on this machine, or its simulator keyboard, that failed.
fn host(message: String) -> KeyFailure {
    KeyFailure::NotPressed(smix_error::Cause::Host, message)
}

/// Where keys go from one connection to a runner: the host's keyboard, the
/// record of which simulators had one set on through smix, and what the
/// runner said of its routes.
pub(crate) struct KeyPath {
    pub(crate) host: Arc<dyn HostKeys>,
    pub(crate) record: Arc<dyn KeyboardRecord>,
    /// Set once the runner answered that it has no `/keyboard-state`.
    no_keyboard_state: AtomicBool,
}

impl KeyPath {
    pub(crate) fn new() -> Self {
        Self::with(Arc::new(SimulatorKeys), Arc::new(MachineRecord))
    }

    pub(crate) fn with(host: Arc<dyn HostKeys>, record: Arc<dyn KeyboardRecord>) -> Self {
        Self {
            host,
            record,
            no_keyboard_state: AtomicBool::new(false),
        }
    }

    /// The keyboard state, asked once of a runner that has no such route.
    async fn state(
        &self,
        runner: &HttpRunnerClient,
        focus: Focus,
    ) -> Result<Option<KeyboardState>, RunnerTransportError> {
        if self.no_keyboard_state.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let state = runner.keyboard_state(focus).await?;
        if state.is_none() {
            // which routes a runner serves does not change while it runs
            self.no_keyboard_state.store(true, Ordering::Relaxed);
        }
        Ok(state)
    }

    /// Whether the runner is asked for its keyboard state before `asked`. A
    /// key nobody judges, on a machine where no keyboard was set on through
    /// smix, is not: it goes to the runner as it did before there was a
    /// keyboard to set, and costs a flow nothing more.
    fn asks(&self, asked: &KeyAsked, typed: &str, judged: bool) -> Result<bool, KeyFailure> {
        match asked {
            KeyAsked::Combo(_) => Ok(true),
            KeyAsked::Key(_) if judged => Ok(true),
            KeyAsked::Key(_) => self.record.any_set().map_err(|e| {
                host(format!(
                    "pressing {typed}: whether a hardware keyboard was set on through smix on \
                     this machine could not be read, so the key is not pressed: {e}"
                ))
            }),
        }
    }

    /// Press `asked`, named `typed` in what is said of it, where the
    /// device's keyboard state says. `judged` reads the focused element
    /// before and after; without it no snapshot is taken for the key.
    pub(crate) async fn press(
        &self,
        runner: &HttpRunnerClient,
        asked: &KeyAsked,
        typed: &str,
        judged: bool,
    ) -> Result<KeyPressed, KeyFailure> {
        let focus = if judged { Focus::Read } else { Focus::Skip };
        let before = if is_device_button(asked) || !self.asks(asked, typed, judged)? {
            None
        } else {
            self.state(runner, focus).await?
        };
        let udid = before.as_ref().and_then(|s| s.udid.as_deref());
        // only a simulator the runner names has a record to look up
        let set = match (&before, udid) {
            (Some(state), Some(udid)) if state.device == KeyboardDevice::Simulator => {
                self.record.set_through_smix(udid).map_err(|e| {
                    host(format!(
                        "pressing {typed}: whether a hardware keyboard was set on for {udid} \
                         through smix could not be read, so the key is not pressed: {e}"
                    ))
                })?
            }
            (Some(_), Some(_) | None) | (None, Some(_) | None) => false,
        };
        let sent_as = match (route(before.as_ref(), set, asked), udid) {
            (KeyRoute::Hardware(chord), Some(udid)) => {
                // XCUIElement.typeKey moves no focus and fires no key command: never used
                self.host.press(udid, &chord).await.map_err(|e| {
                    host(format!(
                        "pressing {typed} on the hardware keyboard of {udid}: {e}"
                    ))
                })?;
                SentAs::HardwareKey
            }
            (KeyRoute::Hardware(_), None) => {
                unreachable!("a keyboard is set through smix by the simulator's UDID")
            }
            (KeyRoute::Runner(key, sent_as), _) => {
                runner.press_key(key).await?;
                sent_as
            }
            (KeyRoute::Refused(why), _) => {
                let said = refusal(asked, typed, &why, udid);
                return Err(KeyFailure::NotPressed(why.cause(), said));
            }
        };
        let after = match (&before, judged) {
            (Some(before), true) => {
                // focus moves a moment after the key: read while it is where it was
                let moved = |after: &Option<KeyboardState>| {
                    after
                        .as_ref()
                        .is_none_or(|after| stayed(before, after).is_none())
                };
                let read = crate::looked::until(|| self.state(runner, Focus::Read), moved).await;
                // the key is down: a read that fails now is said, never an error
                match read {
                    Ok(Some(state)) => AfterKey::Read(state),
                    Ok(None) => AfterKey::Unread(
                        "the runner answered that it has no /keyboard-state route".into(),
                    ),
                    Err(e) => AfterKey::Unread(e.to_string()),
                }
            }
            (Some(_), false) | (None, true | false) => AfterKey::NotAsked,
        };
        Ok(KeyPressed {
            sent_as,
            before,
            after,
            hardware_keyboard_set: set,
        })
    }
}

impl IosDriver {
    /// Press a simulator's hardware keys through `keys` instead of
    /// SimulatorKit: for a caller that has no simulator to press them on.
    #[must_use]
    pub fn with_host_keys(mut self, keys: Arc<dyn HostKeys>) -> Self {
        self.keys.host = keys;
        self
    }

    /// Read which simulators had a hardware keyboard set on through smix
    /// from `record` instead of this machine's directory: for a caller
    /// that keeps none there.
    #[must_use]
    pub fn with_keyboard_record(mut self, record: Arc<dyn KeyboardRecord>) -> Self {
        self.keys.record = record;
        self
    }

    /// Press `asked`, and say how it was sent and what had focus before
    /// and after. `typed` is the key as the caller named it, and how a
    /// refusal names it.
    ///
    /// The key goes where the device's keyboard state says
    /// ([`crate::key_route::route`]); a press never connects a keyboard.
    pub async fn press_key_saying(
        &self,
        asked: &KeyAsked,
        typed: &str,
    ) -> Result<KeyPressed, ExpectationFailure> {
        self.press(asked, typed, true).await
    }

    /// `asked`, routed by the device's keyboard state; the focused element
    /// is not read.
    pub(crate) async fn press_routed(&self, asked: &KeyAsked) -> Result<(), ExpectationFailure> {
        self.press(asked, &asked.to_string(), false).await.map(drop)
    }

    async fn press(
        &self,
        asked: &KeyAsked,
        typed: &str,
        judged: bool,
    ) -> Result<KeyPressed, ExpectationFailure> {
        match self.keys.press(&self.runner, asked, typed, judged).await {
            Ok(pressed) => Ok(pressed),
            Err(KeyFailure::Runner(e)) => Err(self.failed(e).await),
            Err(KeyFailure::NotPressed(cause, message)) => Err(not_pressed(cause, message)),
        }
    }
}
