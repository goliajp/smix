//! Driver operations shared by the Node and UniFFI language bindings.
use crate::ios_driver::keys::{HostKeys, KeyFailure, KeyPath, not_pressed};
use crate::key_route::KeyAsked;
use crate::{
    Platform, ScreenAtTouch, absent_route, point_tap, settle::Settle, transport_to_failure,
};
use smix_error::{Cause, FailureCode};
use smix_input::{KeyName, SwipeDirection};
pub use smix_runner_client::RunnerTransportError;
use smix_runner_client::typed_answer::{FOCUS_NOT_IN_TARGET, FOCUS_NOT_SEEN};
use smix_runner_client::{HttpRunnerClient, PerceivedTree};
use smix_runner_wire::typed::TappedSaid;
use smix_runner_wire::{SessionListResponse, SessionOpenRequest, SystemPopup, TapAtCoordResult};
use smix_screen::A11yNode;
use smix_selector_resolver::failure::{ExpectationFailure, typed_without_secret};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;

mod fill;
mod named;
mod session;
mod typed_read;
pub use named::fill_identifier;
pub use session::BindingSession;
pub use typed_read::BindingTypedRead;

/// A failed call as the language SDKs hand it to their caller: the words
/// it always had, and whose failure it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingFailure {
    /// The error's own words: a runner error's sentence, or a failure's
    /// rendering.
    pub message: String,
    /// The code the CLI and the drivers give the same error.
    pub code: FailureCode,
    /// Whose failure it is, read from the error's type.
    pub cause: Cause,
    /// What to do next, when the error says.
    pub hint: Option<String>,
}

impl From<ExpectationFailure> for BindingFailure {
    fn from(failure: ExpectationFailure) -> Self {
        // a typed read already quotes the value in its sentence; the full
        // prompt repeats it in the suggestion for a reads override. A refusal
        // that lists the screen quotes no value, and its hint needs the list
        let message = if failure.typed.is_some() && failure.visible_elements.is_empty() {
            failure.message
        } else {
            failure.to_string()
        };
        Self {
            message,
            code: failure.code,
            cause: failure.cause,
            hint: failure.hint,
        }
    }
}

impl BindingFailure {
    /// An answer of the runner's that the binding could not write out
    /// again as JSON: smix's own, with the code the CLI gives a failure of
    /// smix's own.
    #[must_use]
    pub fn unencoded(message: String) -> Self {
        Self {
            message,
            code: FailureCode::DriverError,
            cause: Cause::Smix,
            hint: None,
        }
    }
}

/// A runner connection for the operations exposed by the language SDKs.
pub struct BindingDriver {
    runner: HttpRunnerClient,
    keys: KeyPath,
    platform: OnceCell<Platform>,
}

impl BindingDriver {
    /// Connect lazily to the runner listening on the specified loopback port.
    pub fn new(port: u16) -> Self {
        Self {
            runner: HttpRunnerClient::new(port),
            keys: KeyPath::new(),
            platform: OnceCell::new(),
        }
    }

    /// Press a simulator's hardware keys through `keys` instead of
    /// SimulatorKit: for a caller that has no simulator to press them on.
    #[must_use]
    pub fn with_host_keys(mut self, keys: Arc<dyn HostKeys>) -> Self {
        self.keys.host = keys;
        self
    }

    /// Read which simulators had a hardware keyboard set on through smix
    /// from `record` instead of this machine's directory.
    #[must_use]
    pub fn with_keyboard_record(mut self, record: Arc<dyn crate::KeyboardRecord>) -> Self {
        self.keys.record = record;
        self
    }

    /// Ask a runner that answered that it has no `/keyboard-state` again
    /// once `after` has passed, instead of
    /// [`KEYBOARD_STATE_ASKED_AGAIN_AFTER`](crate::KEYBOARD_STATE_ASKED_AGAIN_AFTER).
    #[must_use]
    pub fn with_keyboard_state_asked_again_after(mut self, after: std::time::Duration) -> Self {
        self.keys.ask_again_after = after;
        self
    }

    /// The failure `e` is, as the drivers read it: a runner that answered it
    /// has no such route is asked what it is. The binding does not say which
    /// platform it drives, so the hint names both.
    async fn failed(&self, e: RunnerTransportError) -> ExpectationFailure {
        absent_route::asked(&self.runner, None, e, transport_to_failure).await
    }

    /// The failure `e` is, in the words of `e` itself.
    pub async fn failure(&self, e: RunnerTransportError) -> BindingFailure {
        let message = e.to_string();
        BindingFailure {
            message,
            ..self.failed(e).await.into()
        }
    }

    /// `sent`, or the failure its error is.
    pub async fn told<T: Send>(
        &self,
        sent: Result<T, RunnerTransportError>,
    ) -> Result<T, BindingFailure> {
        match sent {
            Ok(done) => Ok(done),
            Err(e) => Err(self.failure(e).await),
        }
    }

    /// Open a session without activating its app. Give the returned handle its own
    /// headers so opening another session cannot retarget an in-flight operation.
    pub async fn open_session(
        &self,
        bundle_id: String,
    ) -> Result<BindingSession, RunnerTransportError> {
        let mut runner = HttpRunnerClient::with_base(self.runner.base());
        let reply = runner
            .open_session(&SessionOpenRequest {
                bundle_id,
                activate: false,
            })
            .await?;
        runner.set_session_id(&reply.session_id);
        Ok(BindingSession {
            driver: Self {
                runner,
                keys: KeyPath::with(
                    Arc::clone(&self.keys.host),
                    Arc::clone(&self.keys.record),
                    self.keys.ask_again_after,
                ),
                platform: OnceCell::new(),
            },
            id: reply.session_id,
        })
    }

    /// List open sessions on this runner.
    pub async fn list_sessions(&self) -> Result<SessionListResponse, RunnerTransportError> {
        self.runner.list_sessions().await
    }

    /// Read the accessibility or semantics tree.
    pub async fn tree(&self) -> Result<PerceivedTree, RunnerTransportError> {
        self.runner.get_tree(None).await
    }

    /// Read current system popups.
    pub async fn system_popups(&self) -> Result<Vec<SystemPopup>, RunnerTransportError> {
        self.runner.system_popups(None).await
    }

    /// Observe the screen and tap once on this connection.
    pub async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<(ScreenAtTouch, TapAtCoordResult), ExpectationFailure> {
        point_tap::tap(
            &self.runner,
            (nx, ny),
            || async {
                match self.tree().await {
                    Ok(tree) => Ok(tree.root),
                    Err(e) => Err(self.failed(e).await),
                }
            },
            Settle::default(),
            |e| self.failed(e),
        )
        .await
    }

    /// Tap an accessibility identifier, the runner looking for it for
    /// `look_for`. Its last look begins at or after that and runs whole, so
    /// zero is one look. Whether it was tapped; a `NotVisible` failure when
    /// the runner's last look saw the element and reported it not hittable, and
    /// a `ScreenNotRead` failure when its time ran out before a look was
    /// read, and a `DriverError` one when the runner said that it failed
    /// itself. `false` is a last look that found nothing, or an answer that
    /// says nothing of what was seen, as runners older than 27 give.
    pub async fn tap_by_id(&self, id: &str, look_for: Duration) -> Result<bool, BindingFailure> {
        let answer = self
            .told(self.runner.tap_by_id_within(id, look_for).await)
            .await?;
        match crate::by_id_refused::refused(id, &answer) {
            Some(failure) => Err(failure.into()),
            None => Ok(answer.ok),
        }
    }

    /// The screen a refusal shows. It can expose a stored secret in an
    /// unmasked field, so a secret's refusal shows none.
    async fn screen(&self, ask: &crate::TypedAsk) -> Option<A11yNode> {
        let now = self.tree().await.ok();
        now.map(|tree| tree.root).filter(|_| !ask.secret)
    }

    /// Type where the keyboard focus is, after what is there, and say what
    /// the field read back.
    ///
    /// `tapped_id` names the element the caller tapped for focus: nothing is
    /// typed when the runner saw the keyboard focus outside it or in no
    /// element, and with an empty id nothing is sent. A runner older than
    /// this library can type without seeing it there: unless the reading's
    /// focus judgment is `in` or `inBox`, the text may then have gone to
    /// another field, and the reading is not `matched`. With `key_events`,
    /// when its look does not see the focus there, iOS types anyway and the
    /// reading is `unread`. `None` asks nothing about focus.
    pub async fn input_text(
        &self,
        text: &str,
        ask: &crate::TypedAsk,
        tapped_id: Option<&str>,
    ) -> Result<crate::TypedRead, BindingFailure> {
        let tapped = tapped_id.map(fill::named).transpose()?;
        let said = match &tapped {
            Some(_) => TappedSaid::Sent,
            None => TappedSaid::NotAsked,
        };
        let asked = tapped_id.map(fill::by_id);
        let sent = self
            .runner
            .input_text(text, ask, &crate::looked::TYPED, tapped.as_ref())
            .await;
        let answer = self
            .told(sent)
            .await
            .map_err(|f| fill::secret_unsaid_in_words(f, text, ask))?;
        if matches!(
            answer.error.as_deref(),
            Some(FOCUS_NOT_IN_TARGET | FOCUS_NOT_SEEN)
        ) && let Some(asked) = &asked
        {
            let screen = self.screen(ask).await;
            let mut e = crate::focus_not_taken::refused("fill", asked, &answer, screen.as_ref());
            // a binding has no such option
            e.say_key_events_as(None);
            return Err(fill::secret_unsaid(e, text, ask).into());
        }
        match crate::typed::read_for_a_binding(
            "fill",
            "/input-text",
            asked.as_ref(),
            answer,
            ask,
            said,
        ) {
            Ok(read) => Ok(ask.secrets(text).fold(read, typed_without_secret)),
            Err(e) => Err(fill::secret_unsaid(e, text, ask).into()),
        }
    }

    /// Press a key, sent where the device's keyboard state says, as the
    /// driver sends it; the focused element is not read.
    pub async fn press_key(&self, key: KeyName) -> Result<(), ExpectationFailure> {
        let asked = KeyAsked::Key(key);
        match self
            .keys
            .press(&self.runner, &asked, &asked.to_string(), false)
            .await
        {
            Ok(_) => Ok(()),
            Err(KeyFailure::Runner(e)) => Err(self.failed(e).await),
            Err(KeyFailure::NotPressed(cause, message)) => Err(not_pressed(cause, message)),
        }
    }

    /// Scroll once in the requested content direction.
    pub async fn swipe_once(&self, direction: SwipeDirection) -> Result<(), RunnerTransportError> {
        self.runner.swipe_once(direction).await
    }

    /// Swipe between two normalized points.
    pub async fn swipe_at_norm_coord(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), RunnerTransportError> {
        self.runner.swipe_at_norm_coord(from, to).await
    }
}
