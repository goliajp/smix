//! What is typed into a masked field is kept like a secret, named or not.
//!
//! `inputText: { secret: … }` keeps a value out of everything a run writes.
//! A password typed as plain `inputText` did not get that, and it still
//! surfaced: a keyboard offered it back in its suggestion strip, and the
//! tree saved with the next failure carried it. The field says it masks —
//! by its role, or by showing only bullets — so the run can tell without
//! being told.

use smix_sdk::{A11yNode, ExpectationFailure, FailureCode, FailureInit, Role};

use super::{Adapter, RunError, RunStepReport, names_a_point_off_the_tree};
use crate::AppLike;
use smix_sdk::{PlaceTap, Selector, TypedAsk};
use smix_selector_resolver::failure::typed_without_secret;

/// What a masked field shows for each character: UIKit and Compose draw
/// `•`, some Android keyboards' fields `●`.
const BULLETS: [char; 2] = ['\u{2022}', '\u{25CF}'];

fn masks(n: &A11yNode) -> bool {
    n.role == Some(Role::SecureTextField)
        || [n.text.as_deref(), n.value.as_deref()]
            .into_iter()
            .flatten()
            .any(|t| !t.is_empty() && t.chars().all(|c| BULLETS.contains(&c)))
}

/// What a typing step can still do to get key-events mode.
pub(crate) enum KeyEventsLeft {
    /// Its own key, or the run's flag.
    KeyOrFlag,
    /// The flag alone: a paste of the clipboard has no form that takes the key.
    FlagOnly,
    /// Nothing: the step is in the mode by its own key.
    AlreadyForced,
    /// Nothing: a text that is set uses no keys.
    SetsText,
}

impl KeyEventsLeft {
    fn of_input(set: bool, ask: &TypedAsk) -> Self {
        match (set, ask.key_events) {
            (true, _) => Self::SetsText,
            (false, true) => Self::AlreadyForced,
            (false, false) => Self::KeyOrFlag,
        }
    }

    pub(crate) fn of_paste(text: Option<&str>, ask: &TypedAsk) -> Self {
        match (text, ask.key_events) {
            (_, true) => Self::AlreadyForced,
            (Some(_), false) => Self::KeyOrFlag,
            (None, false) => Self::FlagOnly,
        }
    }

    fn option(&self) -> Option<&'static str> {
        match self {
            Self::KeyOrFlag => {
                Some("give this step `forceKeyEvents: true`, or run with --force-key-events")
            }
            Self::FlagOnly => Some("run with --force-key-events"),
            Self::AlreadyForced | Self::SetsText => None,
        }
    }

    /// `failure` in the words of this step: its hint, and Android's refusal
    /// of a text it cannot send as keys, which names the run's flag whatever
    /// asked for the mode.
    fn in_this_step_s_words(
        &self,
        failure: ExpectationFailure,
        platform: smix_driver::Platform,
    ) -> ExpectationFailure {
        let mut failure = smix_sdk::key_events_hint(failure, platform, self.option());
        match self {
            Self::AlreadyForced => {
                failure.message = failure.message.replace(
                    "drop --force-key-events",
                    "drop `forceKeyEvents` (and --force-key-events, if the run has it)",
                );
            }
            Self::KeyOrFlag | Self::FlagOnly | Self::SetsText => {}
        }
        failure
    }
}

/// Whether the field holding the focus in `tree` masks what it holds.
pub(super) fn focus_masks(tree: &A11yNode) -> bool {
    (tree.has_focus && masks(tree)) || tree.children.iter().any(focus_masks)
}

/// Where a step types: a field the tree can name, or a place on the screen
/// and whether the step has tapped it already.
pub(super) enum TypedInto {
    Field(Selector),
    Place((f64, f64), PlaceTap),
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// Where to type for a step that names `into`, or the focused field.
    ///
    /// A target the tree cannot read is a place rather than an element,
    /// and the place is the target the runner judges the focus by. A point
    /// is the place as given, and the fill taps it. Words read off the
    /// screen or an anchor are tapped here for the focus and located once
    /// more, because the keyboard coming up can move them; the fill sends
    /// that place without a second tap. When that look finds nothing, or
    /// fails, the place of the tap is sent. One that is not there by the
    /// bound ends the step with nothing typed; the focus may be in any
    /// other field.
    pub(super) async fn place_then_target(
        &mut self,
        into: Option<&Selector>,
        verb: &str,
    ) -> Result<TypedInto, RunError> {
        let Some(named) = into else {
            return Ok(TypedInto::Field(smix_sdk::focused()));
        };
        if !names_a_point_off_the_tree(named) {
            return Ok(TypedInto::Field(named.clone()));
        }
        if let Selector::Point { nx, ny } = named {
            return Ok(TypedInto::Place((*nx, *ny), PlaceTap::Make));
        }
        let bound = smix_driver::TargetLook::usual();
        let Some((nx, ny)) = self.point_for_unreadable(named, bound).await? else {
            return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::ElementNotFound),
                message: format!(
                    "{verb}: {} was not found ({}); nothing was typed",
                    smix_sdk::describe_selector(named),
                    smix_sdk::target_looked::for_how_long(bound)
                ),
                selector: Some(named.clone()),
                ..FailureInit::caused_by(FailureCode::ElementNotFound.usual_cause())
            })));
        };
        self.app.tap_at_coord(nx, ny).await?;
        // the keyboard can still be moving the field when the tap answers
        let tap = PlaceTap::made(self.app.platform()).await;
        let now = self
            .point_for_unreadable(named, std::time::Duration::ZERO)
            .await
            .ok()
            .flatten();
        Ok(TypedInto::Place(now.unwrap_or((nx, ny)), tap))
    }

    pub(crate) fn typed_ask(
        &self,
        text: Option<&str>,
        reads: Option<String>,
        key_events: bool,
    ) -> TypedAsk {
        let secret = [text, reads.as_deref()]
            .into_iter()
            .flatten()
            .any(|value| self.secrets.iter().any(|s| s == value));
        TypedAsk {
            reads,
            secret,
            key_events,
        }
    }

    pub(crate) fn expand_typing_text(
        &mut self,
        value: Option<&str>,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<Option<String>, RunError> {
        value
            .map(|value| self.expand_template(value, at, warnings))
            .transpose()
    }

    /// `inputText` and `setText`: into the focused field, or into `into`.
    pub(crate) async fn input_text(
        &mut self,
        text: &str,
        into: Option<&Selector>,
        verb: &str,
        set: bool,
        ask: TypedAsk,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let target = self.place_then_target(into, verb).await?;
        let done = match (target, set) {
            (TypedInto::Field(target), true) => self.app.set_text(&target, text, &ask).await,
            (TypedInto::Field(target), false) => self.app.fill(&target, text, &ask).await,
            (TypedInto::Place(at, tap), true) => self.app.set_text_at(at, text, &ask, tap).await,
            (TypedInto::Place(at, tap), false) => self.app.fill_at(at, text, &ask, tap).await,
        };
        let left = KeyEventsLeft::of_input(set, &ask);
        self.finish_typing(done, Some(text), &ask, left, warnings)
            .await
    }

    pub(crate) async fn finish_typing(
        &mut self,
        done: super::app_like::Typed,
        text: Option<&str>,
        ask: &TypedAsk,
        left: KeyEventsLeft,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        self.keep_if_masked([text, ask.reads.as_deref()]).await;
        let read = done.map_err(|e| {
            let e = left.in_this_step_s_words(e, self.app.platform());
            let e = match text {
                Some(text) => e.without_typed(text),
                None => e,
            };
            self.without_secrets(e)
        })?;
        let read = if ask.secret {
            read.without_text()
        } else {
            read
        };
        let read = self
            .secrets
            .iter()
            .fold(read, |read, secret| typed_without_secret(read, secret));
        if let Some(warning) = read.warning() {
            self.warn_once(warning.to_string(), warnings);
        }
        Ok(RunStepReport::Typed(read))
    }

    /// Keep the typed and expected texts as secrets if the focused field masks.
    async fn keep_if_masked(&mut self, values: [Option<&str>; 2]) {
        let has_new = values
            .into_iter()
            .flatten()
            .any(|value| !value.is_empty() && !self.secrets.iter().any(|s| s == value));
        if has_new && self.app.tree().await.is_ok_and(|t| focus_masks(&t)) {
            for value in values.into_iter().flatten().filter(|s| !s.is_empty()) {
                self.keep_secret(value);
            }
        }
    }

    pub(super) fn keep_secret(&mut self, value: &str) {
        if !self.secrets.iter().any(|s| s == value) {
            self.secrets.push(value.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(json: serde_json::Value) -> A11yNode {
        let mut base = serde_json::json!({
            "rawType": "other", "elementTypeRaw": 0,
            "bounds": {"x": 0, "y": 0, "w": 10, "h": 10},
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": [],
        });
        base.as_object_mut()
            .expect("object")
            .extend(json.as_object().expect("object").clone());
        serde_json::from_value(base).expect("a node")
    }

    fn screen(field: serde_json::Value) -> A11yNode {
        let mut root = node(serde_json::json!({}));
        root.children = vec![node(serde_json::json!({"text": "Sign in"})), node(field)];
        root
    }

    #[test]
    fn a_focused_field_showing_only_bullets_masks() {
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": "•••••••"})
        )));
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "value": "●●●●"})
        )));
    }

    #[test]
    fn a_focused_secure_field_masks_even_empty() {
        assert!(focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "role": "secureTextField"})
        )));
    }

    #[test]
    fn a_plain_focused_field_does_not() {
        assert!(!focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": "alice"})
        )));
        assert!(!focus_masks(&screen(
            serde_json::json!({"hasFocus": true, "text": ""})
        )));
    }

    #[test]
    fn a_focused_control_that_says_its_state_does_not() {
        for state in ["On", "3 of 5", "Empty"] {
            assert!(!focus_masks(&screen(
                serde_json::json!({"hasFocus": true, "value": state})
            )));
        }
    }

    #[test]
    fn a_masked_field_without_the_focus_does_not() {
        // the value typed went to the focused field, not to this one
        assert!(!focus_masks(&screen(serde_json::json!({"text": "•••"}))));
    }
}
