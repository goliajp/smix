//! Typing on Android: into the field that holds focus, and emptying it.

use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_client::{IncludeScope, RunnerTransportError};
use smix_runner_wire::typed::{Cleared, TappedSaid, TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::android::AndroidDriver;
use crate::android_aim::{FocusRect, resolve_rect_with_implicit_wait};
use crate::field_first::FieldSelection;
use crate::focus_moved::{self, BeforeKeys};
use crate::focus_not_taken;
use crate::looked::TYPED;
use crate::tapped_field::TappedField;
use crate::typed;

/// How the text goes into the field: typed through the keyboard, or set
/// on the field with `ACTION_SET_TEXT`, which no keyboard sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Type,
    Set,
}

impl Entry {
    fn verb(self) -> &'static str {
        match self {
            Entry::Type => "fill",
            Entry::Set => "set_text",
        }
    }
}

/// What the runner calls the refusal when no editable field holds focus.
pub(crate) const NO_FOCUSED_FIELD: &str = "no_focused_field";

/// How a fill puts its text in: what the caller asked, whether the field
/// is emptied first, and through which entry.
pub(crate) struct How<'a> {
    pub(crate) ask: &'a TypedAsk,
    pub(crate) clear_first: bool,
    pub(crate) entry: Entry,
}

struct AndroidFieldTap {
    rect: FocusRect,
    tapped: TappedField,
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
        if matches!(selector, Selector::Focused { .. }) {
            return self.fill_focused(&field, text, how).await;
        }
        let at = self.tap_text_field(verb, &field, look_for).await?;
        let before = match how.clear_first {
            true => Some(
                self.clear_focused_field(verb, &field, Some(&at), how.ask)
                    .await?,
            ),
            false => None,
        };
        let typed = self.post_text(text, Some(&at), &how).await;
        let answer = self
            .told(&format!("{verb}: input_text failed"), typed)
            .await?;
        let answer = focus_not_taken::check(self, verb, &field, answer).await?;
        let before_keys = BeforeKeys::from(&answer);
        let read = typed::read_of(
            verb,
            "/input-text",
            Some(selector),
            cleared_before(answer, before),
            how.ask,
            at.tapped.said,
        )?;
        Ok(focus_moved::read_field(self, &field, read, how.ask, text, before_keys).await)
    }

    async fn tap_text_field(
        &self,
        verb: &str,
        field: &FieldSelection<'_>,
        look_for: Duration,
    ) -> Result<AndroidFieldTap, ExpectationFailure> {
        let aim = resolve_rect_with_implicit_wait(self, field.target(), field.include, look_for)
            .await
            .map_err(|e| field.say_failure(e))?;
        let (nx, ny) = aim.point;
        let sent = self.runner().tap_at_norm_coord(nx, ny).await;
        self.told(&format!("{verb}: focus tap failed"), sent)
            .await?;
        Ok(AndroidFieldTap {
            rect: aim.rect,
            tapped: TappedField::after_tap(crate::Platform::Android, self.runner(), aim.identity)
                .await,
        })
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
                    .input_text_in(text, at.rect, how.ask, &TYPED, at.tapped.identity.as_ref())
                    .await
            }
            (Entry::Set, None) => runner.set_text(text, how.ask, &TYPED).await,
            (Entry::Set, Some(at)) => {
                runner
                    .set_text_in_tapped(text, at.rect, how.ask, &TYPED, at.tapped.identity.as_ref())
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
        let before = match how.clear_first {
            true => Some(self.clear_focused_field(verb, field, None, how.ask).await?),
            false => None,
        };
        match self.post_text(text, None, &how).await {
            Ok(answer) => {
                let answer = focus_not_taken::check(self, verb, field, answer).await?;
                let answer = cleared_before(answer, before);
                typed::read_of(
                    verb,
                    "/input-text",
                    Some(field.asked),
                    answer,
                    how.ask,
                    TappedSaid::NotAsked,
                )
            }
            Err(e) => Err(self.failed_as(e, |e| focused_input_failure(&e)).await),
        }
    }

    pub(crate) async fn clear_input(
        &self,
        selector: &Selector,
        include: Option<IncludeScope>,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        let field = FieldSelection::new(selector, include);
        let at = if matches!(selector, Selector::Focused { .. }) {
            None
        } else {
            Some(self.tap_text_field("clear", &field, look_for).await?)
        };
        self.clear_focused_field("clear", &field, at.as_ref(), &TypedAsk::default())
            .await
    }

    /// Clear once through the runner, using the same tap as any input that follows.
    async fn clear_focused_field(
        &self,
        stage: &str,
        field: &FieldSelection<'_>,
        at: Option<&AndroidFieldTap>,
        ask: &TypedAsk,
    ) -> Result<Cleared, ExpectationFailure> {
        let done = match at {
            Some(at) => {
                self.runner()
                    .clear_text_in(at.rect, ask, &TYPED, at.tapped.identity.as_ref())
                    .await
            }
            None => self.runner().clear_text(ask, &TYPED).await,
        };
        let answer = self
            .told(&format!("{stage}: clear-first failed"), done)
            .await?;
        let answer = focus_not_taken::check(self, stage, field, answer).await?;
        typed::cleared_of(
            stage,
            "/clear-text",
            None,
            answer,
            ask,
            at.map_or(TappedSaid::NotAsked, |at| at.tapped.said),
        )
    }
}

/// A fill that cleared first: what the field held before is what the
/// clear found in it.
fn cleared_before(mut answer: TypedAnswer, before: Option<Cleared>) -> TypedAnswer {
    if let Some(held) = before.and_then(|c| c.before) {
        answer.before_length = Some(held.chars);
    }
    answer
}

/// A focused-field refusal reads as "nothing to type into", which is
/// what the caller's advice is written for; anything else stays a
/// driver error.
fn focused_input_failure(e: &RunnerTransportError) -> ExpectationFailure {
    let nothing_focused = matches!(
        e,
        RunnerTransportError::RefusedNaming { kind, .. } if kind == NO_FOCUSED_FIELD
    );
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
