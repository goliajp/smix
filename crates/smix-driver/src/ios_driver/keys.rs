use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::ios_driver::key_asks::{self, KeyAsks};
use crate::ios_driver::keyboard_record::{KeyboardRecord, MachineRecord};
use crate::key_route::{KeyAsked, KeyRoute, SentAs, is_device_button, refusal, route};
use crate::*;
use smix_runner_client::{Focus, KeyboardDevice, KeyboardState, RunnerTransportError};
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
        smix_simctl::keyboard::press(udid, std::slice::from_ref(chord))
            .await
            .map_err(|e| e.to_string())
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
    /// The keyboard state after the key: the last one read, for a key
    /// whose ask is read until it holds.
    pub after: AfterKey,
    /// What the key asks that can be read back.
    pub asks: KeyAsks,
    /// How long the state after the key was looked at, where it was read
    /// until the focus moved or the bound passed.
    pub looked: Option<std::time::Duration>,
    /// Whether a hardware keyboard was set on for this simulator through
    /// smix: what the key was routed by, beside what the device reports.
    /// False on a physical device and where no keyboard state was read.
    pub hardware_keyboard_set: bool,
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

    /// Whether the key did what it asks: for tab, return and shift+tab, that
    /// the focused element is another one after it; `Err` says why not, for
    /// any other key its kind. `None` where no keyboard state was read before
    /// it, but for a device button, whose sentence holds everywhere.
    #[must_use]
    pub fn focus_moved(&self) -> Option<Result<(), String>> {
        let Some(before) = self.before.as_ref() else {
            return match self.asks {
                KeyAsks::Nothing(why) if why == key_asks::DEVICE_BUTTON => Some(Err(why.into())),
                KeyAsks::Nothing(_) | KeyAsks::FocusMoves => None,
            };
        };
        if let KeyAsks::Nothing(why) = self.asks {
            return Some(Err(why.into()));
        }
        match &self.after {
            AfterKey::NotAsked => None,
            AfterKey::Unread(why) => Some(Err(format!(
                "the key was sent, and the keyboard state could not be read after it: {why}"
            ))),
            AfterKey::Read(after) => Some(key_asks::moved(before, after)),
        }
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

/// How long a runner that answered that it has no `/keyboard-state` is
/// taken at its word. The one on its port can be another a while later: a
/// runner brought up again, or after smix was updated.
pub const KEYBOARD_STATE_ASKED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// Where keys go from one connection to a runner: the host's keyboard, the
/// record of which simulators had one set on through smix, and what the
/// runner said of its routes.
pub(crate) struct KeyPath {
    pub(crate) host: Arc<dyn HostKeys>,
    pub(crate) record: Arc<dyn KeyboardRecord>,
    /// When the runner last answered that it has no `/keyboard-state`.
    absent_since: Mutex<Option<Instant>>,
    pub(crate) ask_again_after: Duration,
}

impl KeyPath {
    pub(crate) fn new() -> Self {
        Self::with(
            Arc::new(SimulatorKeys),
            Arc::new(MachineRecord),
            KEYBOARD_STATE_ASKED_AGAIN_AFTER,
        )
    }

    pub(crate) fn with(
        host: Arc<dyn HostKeys>,
        record: Arc<dyn KeyboardRecord>,
        ask_again_after: Duration,
    ) -> Self {
        Self {
            host,
            record,
            absent_since: Mutex::new(None),
            ask_again_after,
        }
    }

    /// The keyboard state. A runner that has no such route is not asked
    /// again until `ask_again_after` has passed.
    async fn state(
        &self,
        runner: &HttpRunnerClient,
        focus: Focus,
    ) -> Result<Option<KeyboardState>, RunnerTransportError> {
        let absent_since = *self.absent_since();
        if absent_since.is_some_and(|at| at.elapsed() < self.ask_again_after) {
            return Ok(None);
        }
        let state = runner.keyboard_state(focus).await?;
        *self.absent_since() = state.is_none().then(Instant::now);
        Ok(state)
    }

    fn absent_since(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.absent_since
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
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
        let asks = KeyAsks::of(asked);
        let (after, looked) = match (judged, &before, asks) {
            (true, Some(before), KeyAsks::FocusMoves) => self.until_moved(runner, before).await,
            (false, _, _) | (true, None, _) | (true, Some(_), KeyAsks::Nothing(_)) => {
                (AfterKey::NotAsked, None)
            }
        };
        Ok(KeyPressed {
            sent_as,
            before,
            after,
            asks,
            looked,
            hardware_keyboard_set: set,
        })
    }

    /// The keyboard state read until the focus moved from `before` or the
    /// bound passed. The key is down: a read that fails now is said, never
    /// an error.
    async fn until_moved(
        &self,
        runner: &HttpRunnerClient,
        before: &KeyboardState,
    ) -> (AfterKey, Option<std::time::Duration>) {
        let look = || async {
            match self.state(runner, Focus::Read).await {
                Ok(Some(state)) => Ok(state),
                Ok(None) => Err("the runner answered that it has no /keyboard-state route".into()),
                Err(e) => Err(e.to_string()),
            }
        };
        match key_asks::until_moved(before, look).await {
            Ok((state, took)) => (AfterKey::Read(state), Some(took)),
            Err(why) => (AfterKey::Unread(why), None),
        }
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

    /// Ask a runner that answered that it has no `/keyboard-state` again
    /// once `after` has passed, instead of
    /// [`KEYBOARD_STATE_ASKED_AGAIN_AFTER`].
    #[must_use]
    pub fn with_keyboard_state_asked_again_after(mut self, after: Duration) -> Self {
        self.keys.ask_again_after = after;
        self
    }

    /// Press `asked`, and say how it was sent and what had focus before and after. `typed` is
    /// the key as the caller named it, and how a refusal names it.
    ///
    /// The key goes where the device's keyboard state says
    /// ([`crate::key_route::route`]); a press never connects a keyboard.
    /// back is refused: [`IosDriver::back_saying`] reads what the runner saw.
    pub async fn press_key_saying(
        &self,
        asked: &KeyAsked,
        typed: &str,
    ) -> Result<KeyPressed, ExpectationFailure> {
        if *asked == KeyAsked::Key(KeyName::Back) {
            let why = format!("pressing {typed}: {}", key_asks::BACK_REFUSED);
            return Err(not_pressed(smix_error::Cause::Flow, why));
        }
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
