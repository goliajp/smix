//! Typing on Android: into the field that holds focus, and emptying it.

use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_client::{IncludeScope, RunnerTransportError, input_text_fits};
use smix_runner_wire::typed::{Cleared, TappedSaid, TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::android::AndroidDriver;
use crate::android_field_tap::AndroidFieldTap;
use crate::cleared_first::{ClearedFirst, carried};
use crate::field_first::FieldSelection;
use crate::focus_moved::{self, BeforeKeys};
use crate::focus_not_taken;
use crate::looked::TYPED;
use crate::tapped_field::TappedField;
use crate::typed;

/// How the text goes into the field: typed through the keyboard, or set
/// on the field as a whole (`ACTION_SET_TEXT` on Android), which no
/// keyboard sees. iOS has only the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// Typed through the keyboard.
    Type,
    /// Set on the field without the keyboard.
    Set,
}

impl Entry {
    pub(crate) fn verb(self) -> &'static str {
        match self {
            Entry::Type => "fill",
            Entry::Set => "set_text",
        }
    }
}

/// How a fill puts its text in: what the caller asked, whether the field
/// is emptied first, and through which entry.
pub(crate) struct How<'a> {
    pub(crate) ask: &'a TypedAsk,
    pub(crate) clear_first: bool,
    pub(crate) entry: Entry,
}

impl<'a> How<'a> {
    pub(crate) fn new(ask: &'a TypedAsk, clear_first: bool, entry: Entry) -> Self {
        Self {
            ask,
            clear_first,
            entry,
        }
    }
}

impl AndroidDriver {
    /// Put `text` in the field `selector` names, the one way `how` says,
    /// looking for that field for `look_for`.
    ///
    /// Host-resolve → tap to focus → `/input-text`, naming the field by
    /// its box. The key-events mode is the runner's to honour, through
    /// the header every request carries: it changes how the characters
    /// are sent, never which field they go to.
    pub(crate) async fn enter_text(
        &self,
        selector: &Selector,
        text: &str,
        include: Option<IncludeScope>,
        how: How<'_>,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        let verb = how.entry.verb();
        let field = FieldSelection::new(selector, include);
        let typing = format!("{verb}: input_text failed");
        if how.clear_first {
            // once the clear is sent, what the field held is gone
            self.told(&typing, input_text_fits(text, &TYPED, None))
                .await?;
        }
        if matches!(selector, Selector::Focused { .. }) {
            return self.fill_focused(&field, text, how).await;
        }
        let at = self.tap_text_field(verb, &field, look_for).await?;
        let (read, before_keys) = self.enter_after_tap(&field, text, &at, &how).await?;
        let focused = before_keys.focused.clone();
        let read = focus_moved::read_field(self, &field, read, how.ask, text, before_keys).await;
        let inputs = &at.tapped.inputs;
        Ok(inputs.warned_in(selector, how.ask.secret, focused.as_ref(), read))
    }

    /// The clear `how` asks for and the text, sent with the target `at`
    /// names, and the runner's reading of them.
    pub(crate) async fn enter_after_tap(
        &self,
        field: &FieldSelection<'_>,
        text: &str,
        at: &AndroidFieldTap,
        how: &How<'_>,
    ) -> Result<(TypedRead, BeforeKeys), ExpectationFailure> {
        let verb = how.entry.verb();
        let first = self.clear_first(verb, field, Some(at), how).await?;
        let failed = |e, nothing_typed| match &first {
            Some(first) if nothing_typed => first.told_in(verb, e, how.ask.secret),
            Some(first) => first.told_beside(e),
            None => e,
        };
        let after_clear = first.as_ref().and_then(|first| at.after_clear(first.rect));
        let at = after_clear.as_ref().unwrap_or(at);
        let typed = self.post_text(text, Some(at), how).await;
        if let Err(e) = &typed
            && let Some(saw) = focus_not_taken::no_focused_field(e)
        {
            let e =
                focus_not_taken::typing_refused(self, verb, field, saw, &at.tapped, how.ask.secret)
                    .await;
            return Err(failed(e, true));
        }
        let answer = self
            .told(&format!("{verb}: input_text failed"), typed)
            .await;
        let answer = answer.map_err(|e| failed(e, false))?;
        let answer = focus_not_taken::check(self, verb, field, answer, &at.tapped, how.ask.secret)
            .await
            .map_err(|e| failed(e, true))?;
        let before_keys = BeforeKeys::from(&answer);
        let read = typed::read_of(
            verb,
            "/input-text",
            Some(field.asked),
            carried(first.as_ref(), answer),
            how.ask,
            at.tapped.said,
        )
        .map_err(|e| failed(e, false))?;
        Ok((read, before_keys))
    }

    /// The clear a fill asked for, made before anything is typed.
    async fn clear_first(
        &self,
        verb: &str,
        field: &FieldSelection<'_>,
        at: Option<&AndroidFieldTap>,
        how: &How<'_>,
    ) -> Result<Option<ClearedFirst>, ExpectationFailure> {
        if !how.clear_first {
            return Ok(None);
        }
        self.clear_focused_field(verb, field, at, how.ask, how.entry)
            .await?
            .typing_goes_on(verb, field.asked)
            .map(Some)
    }

    async fn post_text(
        &self,
        text: &str,
        at: Option<&AndroidFieldTap>,
        how: &How<'_>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let runner = self.runner();
        match (how.entry, at) {
            (Entry::Type, None) => runner.input_text(text, how.ask, &TYPED, None).await,
            (Entry::Type, Some(at)) => {
                runner
                    .input_text_in(
                        text,
                        at.rect,
                        how.ask,
                        &TYPED,
                        at.tapped.identity.as_ref(),
                        at.field_note,
                    )
                    .await
            }
            (Entry::Set, None) => runner.set_text(text, how.ask, &TYPED).await,
            (Entry::Set, Some(at)) => {
                runner
                    .set_text_in_tapped(
                        text,
                        at.rect,
                        how.ask,
                        &TYPED,
                        at.tapped.identity.as_ref(),
                        at.field_note,
                    )
                    .await
            }
        }
    }

    /// Type `text` where input focus already is, without touching the
    /// screen.
    ///
    /// There is nothing to aim at: the caller named no field. Resolving
    /// "the focused element" and tapping its centre was the old way, and
    /// the tap is what went wrong — on a consumer's number pad it pressed
    /// the `1` key, so the field held one digit more than was typed. The
    /// runner already types into the focused editable node and reads it
    /// back, so a tap adds nothing but a chance to press something else.
    async fn fill_focused(
        &self,
        field: &FieldSelection<'_>,
        text: &str,
        how: How<'_>,
    ) -> Result<TypedRead, ExpectationFailure> {
        let verb = how.entry.verb();
        let first = self.clear_first(verb, field, None, &how).await?;
        let failed = |e, nothing_typed| match &first {
            Some(first) if nothing_typed => first.told_in(verb, e, how.ask.secret),
            Some(first) => first.told_beside(e),
            None => e,
        };
        match self.post_text(text, None, &how).await {
            Ok(answer) => {
                let answer = focus_not_taken::check(
                    self,
                    verb,
                    field,
                    answer,
                    &TappedField::NOT_ASKED,
                    how.ask.secret,
                )
                .await
                .map_err(|e| failed(e, true))?;
                let answer = carried(first.as_ref(), answer);
                typed::read_of(
                    verb,
                    "/input-text",
                    Some(field.asked),
                    answer,
                    how.ask,
                    TappedSaid::NotAsked,
                )
                .map_err(|e| failed(e, false))
            }
            Err(e) => {
                let nothing_typed = no_field_had_focus(&e);
                let e = self.failed_as(e, |e| focused_input_failure(&e)).await;
                Err(failed(e, nothing_typed))
            }
        }
    }

    pub(crate) async fn clear_input(
        &self,
        selector: &Selector,
        ask: &TypedAsk,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        let field = FieldSelection::new(selector, include);
        let at = if matches!(selector, Selector::Focused { .. }) {
            None
        } else {
            Some(self.tap_text_field("clear", &field, look_for).await?)
        };
        self.clear_focused_field("clear", &field, at.as_ref(), ask, Entry::Type)
            .await
            .map(|first| first.cleared)
    }

    /// Clear once through the runner, using the same tap as any input that follows.
    async fn clear_focused_field(
        &self,
        stage: &str,
        field: &FieldSelection<'_>,
        at: Option<&AndroidFieldTap>,
        ask: &TypedAsk,
        entry: Entry,
    ) -> Result<ClearedFirst, ExpectationFailure> {
        // a text set without the keyboard is for a field that keys upset
        let set_first = entry == Entry::Set;
        let done = match at {
            Some(at) => {
                self.runner()
                    .clear_text_in(
                        at.rect,
                        ask,
                        &TYPED,
                        at.tapped.identity.as_ref(),
                        at.field_note,
                        set_first,
                    )
                    .await
            }
            // nothing was tapped, so no field is said to have refused the focus
            None => match self.runner().clear_text(ask, &TYPED, None, set_first).await {
                Ok(answer) if answer.no_field_to_clear() => Err(answer.clear_refusal()),
                done => done,
            },
        };
        let answer = self
            .told(&format!("{stage}: clear-first failed"), done)
            .await?;
        let not_asked = TappedField::NOT_ASKED;
        let tapped = at.map_or(&not_asked, |at| &at.tapped);
        let answer = focus_not_taken::check(self, stage, field, answer, tapped, ask.secret).await?;
        let said = at.map_or(TappedSaid::NotAsked, |at| at.tapped.said);
        typed::cleared_of(
            stage,
            "/clear-text",
            Some(field.asked),
            answer.clone(),
            ask,
            said,
        )
        .map(|cleared| ClearedFirst::of(cleared, answer, said))
    }
}

/// The runner's refusal before any key, for want of a field to type into.
fn no_field_had_focus(e: &RunnerTransportError) -> bool {
    focus_not_taken::no_focused_field(e).is_some()
}

/// A focused-field refusal reads as "nothing to type into", which is
/// what the caller's advice is written for; anything else stays a
/// driver error.
fn focused_input_failure(e: &RunnerTransportError) -> ExpectationFailure {
    let nothing_focused = no_field_had_focus(e);
    ExpectationFailure::new(FailureInit {
        code: Some(if nothing_focused {
            FailureCode::ElementNotFound
        } else {
            FailureCode::DriverError
        }),
        message: format!("AndroidDriver::fill: {e}"),
        no_runner_answered: crate::no_runner_answered(e),
        runner_hung_up: crate::the_runner_hung_up(e),
        ..FailureInit::caused_by(if nothing_focused {
            FailureCode::ElementNotFound.usual_cause()
        } else {
            crate::transport_cause(e)
        })
    })
}

/// A package with no launcher activity to start is an app that cannot
/// run, which is what the caller's advice is written for.
pub(crate) fn foreground_failure(e: &RunnerTransportError) -> ExpectationFailure {
    let no_launcher = matches!(
        e,
        RunnerTransportError::RefusedNaming { kind, .. } if kind == "no_launcher"
    );
    ExpectationFailure::new(FailureInit {
        code: Some(if no_launcher {
            FailureCode::AppNotRunning
        } else {
            FailureCode::DriverError
        }),
        message: format!("AndroidDriver::foreground: {e}"),
        no_runner_answered: crate::no_runner_answered(e),
        runner_hung_up: crate::the_runner_hung_up(e),
        ..FailureInit::caused_by(if no_launcher {
            FailureCode::AppNotRunning.usual_cause()
        } else {
            crate::transport_cause(e)
        })
    })
}

#[cfg(test)]
#[path = "android_input_tests.rs"]
mod tests;
