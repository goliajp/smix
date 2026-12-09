use std::sync::atomic::Ordering;

use crate::key_route::{KeyAsked, KeyRoute, SentAs, is_device_button, refusal, route};
use crate::*;
use smix_runner_client::KeyboardState;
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

/// What a key press came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPressed {
    /// How the key was sent.
    pub sent_as: SentAs,
    /// The keyboard state read before the key; `None` for a device
    /// button, which does not depend on it, and for a runner that reports
    /// none.
    pub before: Option<KeyboardState>,
    /// The keyboard state read after the key, where one was read before.
    pub after: Option<KeyboardState>,
}

impl KeyPressed {
    /// Whether the focused element is another one after the key: the one
    /// thing read around a key. `None` where no keyboard state was read;
    /// `Err` says focus stayed, and on what.
    #[must_use]
    pub fn focus_moved(&self) -> Option<Result<(), String>> {
        let (before, after) = (self.before.as_ref()?, self.after.as_ref()?);
        if before.focused != after.focused {
            return Some(Ok(()));
        }
        let same = match &after.focused {
            Some(element) => element.to_string(),
            None => "nothing is focused".into(),
        };
        Some(Err(format!(
            "the focused element is the same before and after the key ({same}); what else the \
             key did is the app's state"
        )))
    }
}

fn not_pressed(message: String) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message,
        ..Default::default()
    })
}

impl IosDriver {
    /// Press a simulator's hardware keys through `keys` instead of
    /// SimulatorKit: for a caller that has no simulator to press them on.
    #[must_use]
    pub fn with_host_keys(mut self, keys: std::sync::Arc<dyn HostKeys>) -> Self {
        self.host_keys = keys;
        self
    }

    /// Press `asked`, and say how it was sent and what had focus before
    /// and after.
    ///
    /// The key goes where the device's keyboard state says
    /// ([`crate::key_route::route`]); a press never connects a keyboard.
    pub async fn press_key_saying(
        &self,
        asked: &KeyAsked,
    ) -> Result<KeyPressed, ExpectationFailure> {
        self.press(asked, true).await
    }

    /// `asked`, routed by the device's keyboard state.
    pub(crate) async fn press_routed(&self, asked: &KeyAsked) -> Result<(), ExpectationFailure> {
        self.press(asked, false).await.map(drop)
    }

    /// The keyboard state, asked once of a runner that has no such route.
    async fn keyboard_state(&self) -> Result<Option<KeyboardState>, ExpectationFailure> {
        if self.no_keyboard_state.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let state = self.told(self.runner.keyboard_state().await).await?;
        if state.is_none() {
            // which routes a runner serves does not change while it runs
            self.no_keyboard_state.store(true, Ordering::Relaxed);
        }
        Ok(state)
    }

    async fn press(
        &self,
        asked: &KeyAsked,
        read_after: bool,
    ) -> Result<KeyPressed, ExpectationFailure> {
        let before = if is_device_button(asked) {
            None
        } else {
            self.keyboard_state().await?
        };
        let udid = before.as_ref().and_then(|s| s.udid.as_deref());
        let sent_as = match route(before.as_ref(), asked) {
            KeyRoute::Hardware(chord) => {
                let Some(udid) = udid else {
                    return Err(not_pressed(format!(
                        "pressing {asked}: the runner says a hardware keyboard is connected to a \
                         simulator and names no UDID, so the host has no device to press the key on."
                    )));
                };
                // XCUIElement.typeKey moves no focus and fires no key command: never used
                self.host_keys.press(udid, &chord).await.map_err(|e| {
                    not_pressed(format!(
                        "pressing {asked} on the hardware keyboard of {udid}: {e}"
                    ))
                })?;
                SentAs::HardwareKey
            }
            KeyRoute::Runner(key, sent_as) => {
                self.told(self.runner.press_key(key).await).await?;
                sent_as
            }
            KeyRoute::Refused(why) => return Err(not_pressed(refusal(asked, &why, udid))),
        };
        let after = if read_after && before.is_some() {
            self.keyboard_state().await?
        } else {
            None
        };
        Ok(KeyPressed {
            sent_as,
            before,
            after,
        })
    }
}
