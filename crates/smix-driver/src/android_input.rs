//! Typing on Android: into the field that holds focus, and emptying it.

use std::time::Duration;

use smix_error::FailureCode;
use smix_runner_client::typed_answer::TypedAnswer;
use smix_runner_client::{IncludeScope, RunnerTransportError};
use smix_runner_wire::typed::{Cleared, TappedSaid, TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

use crate::android::AndroidDriver;
use crate::android_aim::resolve_rect_with_implicit_wait;
use crate::looked::TYPED;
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
const NO_FOCUSED_FIELD: &str = "no_focused_field";

/// How a fill puts its text in: what the caller asked, whether the field
/// is emptied first, and through which entry.
pub(crate) struct How<'a> {
    pub(crate) ask: &'a TypedAsk,
    pub(crate) clear_first: bool,
    pub(crate) entry: Entry,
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
        if matches!(selector, Selector::Focused { .. }) {
            return self.fill_focused(selector, text, how).await;
        }
        let ((nx, ny), rect) =
            resolve_rect_with_implicit_wait(self, selector, include, look_for).await?;
        let tapped = self.runner().tap_at_norm_coord(nx, ny).await;
        self.told(&format!("{verb}: focus tap failed"), tapped)
            .await?;
        let before = match how.clear_first {
            true => Some(self.clear_focused_field(verb, Some(rect), how.ask).await?),
            false => None,
        };
        let typed = self.post_text(text, Some(rect), &how).await;
        let answer = self
            .told(&format!("{verb}: input_text failed"), typed)
            .await?;
        typed::read_of(
            verb,
            "/input-text",
            Some(selector),
            cleared_before(answer, before),
            how.ask,
            TappedSaid::NotAsked,
        )
    }

    async fn post_text(
        &self,
        text: &str,
        rect: Option<(f64, f64, f64, f64)>,
        how: &How<'_>,
    ) -> Result<TypedAnswer, RunnerTransportError> {
        let runner = self.runner();
        match (how.entry, rect) {
            (Entry::Type, None) => runner.input_text(text, how.ask, &TYPED, None).await,
            (Entry::Type, Some(r)) => runner.input_text_in(text, r, how.ask, &TYPED, None).await,
            (Entry::Set, None) => runner.set_text(text, how.ask, &TYPED).await,
            (Entry::Set, Some(r)) => runner.set_text_in(text, r, how.ask, &TYPED).await,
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
    pub(crate) async fn fill_focused(
        &self,
        selector: &Selector,
        text: &str,
        how: How<'_>,
    ) -> Result<TypedRead, ExpectationFailure> {
        let verb = how.entry.verb();
        let before = match how.clear_first {
            true => Some(self.clear_focused_field(verb, None, how.ask).await?),
            false => None,
        };
        match self.post_text(text, None, &how).await {
            Ok(answer) => {
                let answer = cleared_before(answer, before);
                typed::read_of(
                    verb,
                    "/input-text",
                    Some(selector),
                    answer,
                    how.ask,
                    TappedSaid::NotAsked,
                )
            }
            Err(e) => Err(self.failed_as(e, |e| focused_input_failure(&e)).await),
        }
    }

    /// Empty the field that already holds focus, in one request, and say
    /// what it held before and whether it was read empty after.
    ///
    /// This sent fifty `/press-key DELETE` posts — fifty sequential
    /// round trips over the adb forward, and once `fill` began
    /// clearing first, on every fill. It was also wrong: fifty deletes
    /// do not empty a field holding more than fifty characters, so the
    /// new text landed after the remainder while the caller was told
    /// its value had been replaced.
    ///
    /// `at` names the field by where it was tapped. Without it the
    /// runner empties whatever holds focus, and focus does not move
    /// synchronously with the tap that moves it — a fill naming one
    /// Compose field was measured emptying another.
    pub(crate) async fn clear_focused_field(
        &self,
        stage: &str,
        at: Option<(f64, f64, f64, f64)>,
        ask: &TypedAsk,
    ) -> Result<Cleared, ExpectationFailure> {
        let done = match at {
            Some(rect) => self.runner().clear_text_in(rect, ask, &TYPED, None).await,
            None => self.runner().clear_text(ask, &TYPED).await,
        };
        let answer = self
            .told(&format!("{stage}: clear-first failed"), done)
            .await?;
        typed::cleared_of(
            stage,
            "/clear-text",
            None,
            answer,
            ask,
            TappedSaid::NotAsked,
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
mod tests {
    use super::*;

    fn refused(kind: &str) -> RunnerTransportError {
        RunnerTransportError::RefusedNaming {
            endpoint: "/input-text".into(),
            kind: kind.into(),
            saw: "the window stack".into(),
        }
    }

    #[test]
    fn no_launcher_is_an_app_that_cannot_run() {
        assert_eq!(
            foreground_failure(&refused("no_launcher")).code,
            FailureCode::AppNotRunning
        );
        assert_eq!(
            foreground_failure(&refused(NO_FOCUSED_FIELD)).code,
            FailureCode::DriverError
        );
    }

    #[test]
    fn nothing_focused_is_nothing_to_type_into() {
        assert_eq!(
            focused_input_failure(&refused(NO_FOCUSED_FIELD)).code,
            FailureCode::ElementNotFound
        );
    }

    #[test]
    fn a_field_that_took_the_wrong_text_stays_a_driver_error() {
        assert_eq!(
            focused_input_failure(&refused("text_mismatch")).code,
            FailureCode::DriverError
        );
    }
}
