//! `GET /keyboard-state` — whether the device has a hardware keyboard
//! connected, and which element has focus.

use serde::{Deserialize, Serialize};

use crate::{HttpRunnerClient, Replay, RunnerTransportError, classify_error_body};

/// Whether the device has a hardware keyboard connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HardwareKeyboard {
    /// One is connected: the software keyboard does not show.
    Connected,
    /// None is.
    NotConnected,
}

impl HardwareKeyboard {
    /// As the runner writes it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            HardwareKeyboard::Connected => "connected",
            HardwareKeyboard::NotConnected => "not-connected",
        }
    }
}

/// What the runner runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyboardDevice {
    /// A simulator: its keys can be pressed from the host.
    Simulator,
    /// A physical iPhone or iPad.
    Physical,
}

/// The element that has focus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusedElement {
    /// Its accessibility identifier, empty when it has none.
    pub identifier: String,
    /// Its label.
    pub label: String,
    /// Its role, as the tree names roles.
    pub role: String,
}

impl std::fmt::Display for FocusedElement {
    /// The identifier when it has one, else the label, with the role.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.identifier.is_empty() {
            write!(f, "the {} labelled {:?}", self.role, self.label)
        } else {
            write!(f, "the {} {:?}", self.role, self.identifier)
        }
    }
}

/// The runner's answer to `GET /keyboard-state`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyboardState {
    /// Whether a hardware keyboard is connected.
    pub hardware_keyboard: HardwareKeyboard,
    /// A simulator or a physical device.
    pub device: KeyboardDevice,
    /// The simulator's UDID; `None` on a physical device.
    pub udid: Option<String>,
    /// The element the focus system has focus on, else the one with
    /// keyboard focus, else `None`. Also `None` where `focus_read` is false.
    pub focused: Option<FocusedElement>,
    /// Whether the app's elements were read for `focused`: false when the
    /// read was skipped, the app was not in front, or its snapshot failed.
    pub focus_read: bool,
}

/// Whether a read of the keyboard state reads the focused element too.
///
/// The focused element costs the runner a snapshot of the app, which under
/// a modal has taken over a second; whether a keyboard is connected costs
/// none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The keyboard's state and the focused element.
    Read,
    /// The keyboard's state alone: no snapshot is taken.
    Skip,
}

impl HttpRunnerClient {
    /// `GET /keyboard-state`. `None` from a runner that does not serve the
    /// route: an Apple TV's, a watch's, a Vision Pro's, the Android runner,
    /// or one older than the route. It reads; it touches nothing.
    pub async fn keyboard_state(
        &self,
        focus: Focus,
    ) -> Result<Option<KeyboardState>, RunnerTransportError> {
        let endpoint = "/keyboard-state";
        let url = match focus {
            Focus::Read => self.url(endpoint, None),
            Focus::Skip => self.url("/keyboard-state?focused=skip", None),
        };
        let res = self
            .send_with_retry(endpoint, Replay::Safe, |c| self.apply_context(c.get(&url)))
            .await?;
        let status = res.status();
        let body = self.body_of(endpoint, res).await?;
        // a runner without the route answers 404 with no body, the Android
        // runner 501 naming not_implemented; a 404 that says something is
        // the route's own answer
        let absent = match status.as_u16() {
            404 => body.is_empty(),
            501 => body.contains(r#""error":"not_implemented""#),
            _ => false,
        };
        if absent {
            self.record_outcome(endpoint, true, "route absent");
            return Ok(None);
        }
        if !status.is_success() {
            let err = if body.contains("keyboard_state_unreadable") {
                // the route's own refusal: its reason is kept whole
                RunnerTransportError::NonSuccessStatus {
                    endpoint: endpoint.to_string(),
                    status: status.as_u16(),
                    body,
                }
            } else {
                classify_error_body(endpoint, status.as_u16(), &body)
            };
            self.record_outcome(endpoint, false, &err.to_string());
            return Err(err);
        }
        match serde_json::from_str::<KeyboardState>(&body) {
            Ok(state) => {
                self.record_outcome(endpoint, true, "");
                Ok(Some(state))
            }
            Err(e) => {
                let err = RunnerTransportError::MalformedBody {
                    endpoint: endpoint.to_string(),
                    detail: format!("{e} in {}", crate::error_body(&body)),
                };
                self.record_outcome(endpoint, false, &err.to_string());
                Err(err)
            }
        }
    }
}
