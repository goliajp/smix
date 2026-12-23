//! Entering text without the keyboard.

use smix_driver::{TypedAsk, TypedRead};
use smix_error::{Cause, mask_declared_secret};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, typed_without_secret};
use std::time::Duration;

use crate::{App, focused_fill_refusal, now_ms};

/// `out` with a text the caller declared a secret, and what the field was to
/// read in its place, masked: a failure says what the runner said, and an
/// unread reading names the element that held the focus.
pub(crate) fn without_typed_secret(
    out: Result<TypedRead, ExpectationFailure>,
    text: &str,
    ask: &TypedAsk,
) -> Result<TypedRead, ExpectationFailure> {
    match out {
        Ok(read) => Ok(ask.secrets(text).fold(read, typed_without_secret)),
        Err(e) => Err(ask
            .secrets(text)
            .fold(e, |e, secret| e.without_secret(secret))),
    }
}

/// `target` as the ledger keeps it: the caller's own words, with a declared
/// secret masked in them.
pub(crate) fn target_said(target: &Selector, text: &str, ask: &TypedAsk) -> String {
    ask.secrets(text)
        .fold(format!("{target:?}"), |said, secret| {
            mask_declared_secret(&said, secret)
        })
}

/// Whether something can have been entered by a fill or a set of a named
/// field or a place, the clear's deletes among it. A failure that carries a
/// reading was made after some.
pub(crate) fn keys_went_out(out: &Result<TypedRead, ExpectationFailure>) -> bool {
    match out {
        Ok(_) => true,
        Err(e) => e.typed.is_some() || !refused_unsent(e),
    }
}

/// Whether `e`, with no reading, says that nothing was sent to type: its
/// code is a verdict on the target, which is looked for and tapped first;
/// or what was asked cannot be done as asked, which the driver refuses
/// itself; or no runner was there.
fn refused_unsent(e: &ExpectationFailure) -> bool {
    e.code.judges_the_target() || e.cause == Cause::Flow || e.no_runner_answered
}

impl App {
    /// [`Self::fill`] without the keyboard: the field is given its new
    /// content as a whole (`ACTION_SET_TEXT` on Android), so an input
    /// method that composes typed keys into another script cannot change
    /// it. Replaces a named field and appends to the focused one, as
    /// `fill` does. iOS refuses: XCUITest enters text only by typing. A
    /// named field is looked for for `look_for`, zero being one look.
    pub async fn set_text(
        &self,
        selector: &Selector,
        text: &str,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        self.set_text_with(selector, text, &TypedAsk::default(), look_for)
            .await
    }

    /// [`Self::set_text`] with what the field will read and whether the
    /// text is a secret, as [`Self::fill_with`] takes them.
    pub async fn set_text_with(
        &self,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        let at = now_ms();
        let names_a_field = !matches!(selector, Selector::Focused { .. });
        let out = match self.driving() {
            Ok(driver) => {
                driver
                    .set_text(selector, text, ask, None, names_a_field, look_for)
                    .await
            }
            Err(failure) => Err(failure),
        };
        if !names_a_field || keys_went_out(&out) {
            self.ledger
                .record_fill(at, Some(target_said(selector, text, ask)));
        }
        let out = without_typed_secret(out, text, ask);
        self.note_typed("set_text", &out);
        match (out, names_a_field) {
            (Err(e), false) => Err(focused_fill_refusal(e)),
            (other, _) => other,
        }
    }

    /// [`Self::fill_with`], its reading noted for `verb`.
    pub(crate) async fn fill_as(
        &self,
        verb: &'static str,
        selector: &Selector,
        text: &str,
        ask: &TypedAsk,
        look_for: Duration,
    ) -> Result<TypedRead, ExpectationFailure> {
        let at = now_ms();
        let names_a_field = !matches!(selector, Selector::Focused { .. });
        let out = match self.driving() {
            Ok(driver) => {
                driver
                    .fill_for(selector, text, ask, None, names_a_field, look_for)
                    .await
            }
            Err(failure) => Err(failure),
        };
        if !names_a_field || keys_went_out(&out) {
            self.ledger
                .record_fill(at, Some(target_said(selector, text, ask)));
        }
        let out = without_typed_secret(out, text, ask);
        self.note_typed(verb, &out);
        // A fill that named nothing and was refused has two ways out and
        // the driver's sentence mentions neither.
        match (out, names_a_field) {
            (Err(e), false) => Err(focused_fill_refusal(e)),
            (other, _) => other,
        }
    }

    /// [`Self::fill_at`] without the keyboard: the text is set on the field
    /// that took the focus at `point`, in place of what it holds. iOS refuses.
    pub async fn set_text_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &TypedAsk,
        tap: smix_driver::PlaceTap,
    ) -> Result<TypedRead, ExpectationFailure> {
        self.enter_at(point, text, ask, smix_driver::Entry::Set, tap)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_error::FailureCode;
    use smix_selector_resolver::failure::FailureInit;

    #[test]
    fn a_failure_without_a_reading_is_recorded_when_text_can_have_gone_out() {
        let app = Cause::App;
        let mut walked = 0;
        for (code, cause, no_runner_answered, went) in [
            (FailureCode::ElementNotFound, app, false, false),
            (FailureCode::TapMissed, app, false, false),
            (FailureCode::CoordinateSpaceMismatch, app, false, false),
            (FailureCode::DriverError, Cause::Flow, false, false),
            (FailureCode::DriverError, Cause::Host, true, false),
            (FailureCode::DriverError, Cause::Host, false, true),
            (FailureCode::AssertionFailed, app, false, true),
            (FailureCode::Timeout, app, false, true),
        ] {
            let mut e = ExpectationFailure::new(FailureInit {
                code: Some(code),
                no_runner_answered,
                ..FailureInit::caused_by(cause)
            });
            assert_eq!(keys_went_out(&Err(e.clone())), went, "{code:?} {cause:?}");
            e.typed = Some(TypedRead::unread("not read"));
            assert!(keys_went_out(&Err(e)), "{code:?} {cause:?}");
            walked += 1;
        }
        assert_eq!(walked, 8);
    }
}
