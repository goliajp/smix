//! Structured automation failures built from selectors and the observed screen.
mod key_events;
mod masked_selector;
mod redact;
mod render;
mod suggest;
mod untouched;
pub use redact::{typed_holds_secret, typed_without_secret};
use serde::{Deserialize, Serialize};
use smix_error::{Cause, FailureCode, False};
use smix_screen::{ElementSummary, ScreenFacts, WindowInfo};
use smix_selector::Selector;
pub use suggest::{Asked, Written, build_suggestions, suggestions_for};
pub use untouched::{Untouched, WhyUntouched};

/// Structured failure thrown by SDK matchers and driver calls. Shape
/// is AI-feed-back-ready.
///
/// `selector` is the typed `Selector` rather than the wire
/// `serde_json::Value` — callers raising failures from the driver / SDK
/// side already have the typed selector, and `to_prompt` invokes
/// `describe_selector` for stable rendering.
///
/// Serializes as `{ ok: false, cause, code, message, selector, suggestions,
/// visibleElements, hint, screenshot, deviceLog }`; the `ok = false`
/// discriminant identifies the failure branch of a `Result` wire.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectationFailure {
    /// Always `false` for failures. Round-trip discriminator for
    /// `Result<T, ExpectationFailure>` wire.
    pub ok: False,
    /// Whose failure it is. Stated where the failure is built, never
    /// defaulted.
    pub cause: Cause,
    /// Failure code discriminator.
    pub code: FailureCode,
    /// Human-readable summary (and AI-readable when fed into `to_prompt`).
    pub message: String,
    /// Originating selector, when one is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<Selector>,
    /// Ranked near-miss suggestions (edit-distance to label / id / etc.).
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// Snapshot of visible+enabled elements at failure time.
    #[serde(default)]
    pub visible_elements: Vec<ElementSummary>,
    /// Optional one-line hint (e.g. "try `app.wait_for(...)` first").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The smix that produced this failure.
    ///
    /// Not decoration. A consumer wrote up two defects against smix
    /// behaviour that had been fixed hours earlier, quoting an error
    /// message the current build no longer emits — they had no way to
    /// tell whether the smix in front of them contained the fix for
    /// the thing they had just hit. A failure that names its version
    /// makes that answerable from the failure itself.
    ///
    /// Set by [`ExpectationFailure::new`] from the crate version, so no
    /// call site can forget it.
    #[serde(default)]
    pub smix_version: String,
    /// base64-encoded PNG; omitted from default rendering to keep logs lean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
    /// Last-N-lines of captured device log, folded into AI-readable
    /// output for failure-window system context.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub device_log: Vec<String>,
    /// How many elements `visible_elements` was cut from.
    ///
    /// A list of ten read as the whole screen: a consumer built a
    /// detector on it that called every Android failure blind, because
    /// the ten were always the status bar. The total says it is a
    /// sample.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_total: Option<usize>,
    /// The windows the screen held when this failed, focused app first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<WindowInfo>,
    /// Windows the reader could not read. "The app is not in the tree"
    /// and "the app's window could not be read" are different failures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreadable_windows: Option<u32>,
    /// No runner ever answered on the port this failure's request went to.
    ///
    /// Set where the runner client's error is still a type; the exit code
    /// for a runner that is not there is read from this and never from
    /// `message`, which carries what the caller typed. Not on the wire: a
    /// failure read back from JSON was built on another process's port.
    #[serde(skip)]
    pub no_runner_answered: bool,
    /// A runner that had answered is gone: it took this failure's request
    /// and closed the connection without answering it, or it refused the
    /// connection with its `/health` not answering healthy (2xx) within a second.
    ///
    /// Set where the runner client's error is still a type, never read
    /// from `message`. A command exits 6 for it as for
    /// [`ExpectationFailure::no_runner_answered`]; unlike that one, the
    /// request reached a runner and may have acted. Not on the wire.
    #[serde(skip)]
    pub runner_hung_up: bool,
    /// What typing into a field read back, when this failure is a fill's
    /// reading: the facts the message was built from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<smix_runner_wire::typed::TypedRead>,
    /// The verb `typed`'s sentence was built for, so it can be built again.
    #[serde(skip)]
    pub typed_verb: Option<String>,
    /// What the runner said of the keyboard focus, when it answered
    /// `focus_not_in_target` or `focus_not_seen`. A fill may already have
    /// sent its clear before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<smix_runner_wire::typed::FocusRefusal>,
    /// What `hint` says beside its sentence on the key-events option, when
    /// it has one ([`ExpectationFailure::hint_key_events`]): smix's own
    /// words, which hold nothing a caller typed or a screen showed.
    #[serde(skip)]
    pub advice_beside_key_events: Option<&'static str>,
    /// When this failure ends a wait for something to be gone: how many of
    /// its looks read a screen that did not hold the app, and so answered
    /// nothing about the target. On a tap, set when its last look did so, or
    /// when the runner says it failed at looking for or placing the element
    /// and sent no touch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_looks: Option<u32>,
    /// The value a read-back read, when this failure is a change read
    /// back as something other than what was asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<smix_runner_wire::ReadValue>,
    /// Why no touch was sent, when this failure is an action that looked at
    /// a screen it could read and touched nothing. `None` says nothing: the
    /// screen may not have been read, or a touch may have gone in.
    #[serde(skip)]
    pub untouched: Option<Untouched>,
}

/// Builder/Init form for ergonomic construction.
///
/// Not `Default`: a failure that does not say whose it is cannot be
/// built. A site that sets a few fields takes the rest from
/// [`FailureInit::caused_by`].
///
/// ```
/// use smix_error::Cause;
/// use smix_selector_resolver::failure::FailureInit;
/// let init = FailureInit::caused_by(Cause::Flow);
/// assert_eq!(init.cause, Cause::Flow);
/// ```
///
/// ```compile_fail
/// use smix_selector_resolver::failure::FailureInit;
/// let init = FailureInit::default();
/// ```
pub struct FailureInit {
    /// See [`ExpectationFailure::cause`].
    pub cause: Cause,
    /// Optional failure code (defaults to `DriverError` if `None`).
    pub code: Option<FailureCode>,
    /// Human-readable / AI-readable message.
    pub message: String,
    /// Originating selector, when one is available.
    pub selector: Option<Selector>,
    /// Pre-built ranked near-miss suggestions.
    pub suggestions: Vec<String>,
    /// Captured visible+enabled elements at failure time.
    pub visible_elements: Vec<ElementSummary>,
    /// Optional one-line hint string.
    pub hint: Option<String>,
    /// Optional base64 PNG screenshot at failure time.
    pub screenshot: Option<String>,
    /// Optional captured device log tail.
    pub device_log: Vec<String>,
    /// See [`ExpectationFailure::visible_total`].
    pub visible_total: Option<usize>,
    /// See [`ExpectationFailure::windows`].
    pub windows: Vec<WindowInfo>,
    /// See [`ExpectationFailure::unreadable_windows`].
    pub unreadable_windows: Option<u32>,
    /// See [`ExpectationFailure::no_runner_answered`].
    pub no_runner_answered: bool,
    /// See [`ExpectationFailure::runner_hung_up`].
    pub runner_hung_up: bool,
}

impl FailureInit {
    /// An init that says whose failure it is and nothing else; the base
    /// a site spreads under the fields it sets.
    #[must_use]
    pub fn caused_by(cause: Cause) -> Self {
        FailureInit {
            cause,
            code: None,
            message: String::new(),
            selector: None,
            suggestions: Vec::new(),
            visible_elements: Vec::new(),
            hint: None,
            screenshot: None,
            device_log: Vec::new(),
            visible_total: None,
            windows: Vec::new(),
            unreadable_windows: None,
            no_runner_answered: false,
            runner_hung_up: false,
        }
    }

    /// The screen the failure happened on: its elements (already in the
    /// order a reader should meet them), how many there were, whose
    /// windows they sat in, and how many windows could not be read.
    ///
    /// One entry point, so a call site cannot hand over the list and
    /// forget the count that says it is a sample.
    #[must_use]
    pub fn with_screen(mut self, facts: ScreenFacts) -> Self {
        self.visible_elements = facts.elements;
        self.visible_total = Some(facts.total);
        self.windows = facts.windows;
        self.unreadable_windows = (facts.unreadable > 0).then_some(facts.unreadable);
        self
    }

    /// The screen an earlier failure described, carried into a new one.
    ///
    /// For a failure that re-states another (a timeout reported as "not
    /// visible"): copying `visible_elements` by hand left the count and
    /// the windows behind, and the next field added would be left behind
    /// the same way.
    #[must_use]
    pub fn with_screen_from(mut self, earlier: &ExpectationFailure) -> Self {
        self.visible_elements = earlier.visible_elements.clone();
        self.visible_total = earlier.visible_total;
        self.windows = earlier.windows.clone();
        self.unreadable_windows = earlier.unreadable_windows;
        self
    }
}

impl ExpectationFailure {
    /// Construct from an init struct. `code` defaults to `DriverError`
    /// if `init.code` was None (defensive; SDK callers should always
    /// set it).
    pub fn new(init: FailureInit) -> Self {
        ExpectationFailure {
            ok: False(false),
            cause: init.cause,
            code: init.code.unwrap_or(FailureCode::DriverError),
            message: init.message,
            selector: init.selector,
            suggestions: init.suggestions,
            visible_elements: init.visible_elements,
            hint: init.hint,
            smix_version: env!("CARGO_PKG_VERSION").to_string(),
            screenshot: init.screenshot,
            device_log: init.device_log,
            visible_total: init.visible_total,
            windows: init.windows,
            unreadable_windows: init.unreadable_windows,
            no_runner_answered: init.no_runner_answered,
            runner_hung_up: init.runner_hung_up,
            typed: None,
            typed_verb: None,
            focus: None,
            advice_beside_key_events: None,
            unread_looks: None,
            read: None,
            untouched: None,
        }
    }

    /// Whether this failure is a verdict about the screen. A change read
    /// back as something other than asked (`ASSERTION_FAILED` carrying
    /// `read`) is a verdict about what the change reached, not the screen,
    /// so an `optional` block does not skip it. Two failures carry `read`
    /// and still judge the screen: a missed tap, and a field that reads
    /// other text than was typed (`typed` beside `read`).
    #[must_use]
    pub fn judges_the_screen(&self) -> bool {
        let read_otherwise = self.code == FailureCode::AssertionFailed
            && self.read.is_some()
            && self.typed.is_none();
        !read_otherwise && self.code.judges_the_screen()
    }
}
