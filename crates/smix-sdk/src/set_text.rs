//! Entering text without the keyboard.

use smix_driver::{TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;
use std::time::Duration;

use crate::{App, focused_fill_refusal, now_ms};

/// `e` with a text the caller declared a secret, and what the field was to
/// read in its place, masked: a fill that failed with no reading says what
/// the runner said.
pub(crate) fn without_typed_secret(
    e: ExpectationFailure,
    text: &str,
    ask: &TypedAsk,
) -> ExpectationFailure {
    if !ask.secret {
        return e;
    }
    let e = e.without_secret(text);
    match &ask.reads {
        Some(reads) => e.without_secret(reads),
        None => e,
    }
}

/// Whether the keys of a fill into a named field or a place went out, the
/// clear's deletes among them: a failure that carries a reading was made
/// after some, and one without says by its code whether the field was there
/// to type into.
pub(crate) fn keys_went_out(out: &Result<TypedRead, ExpectationFailure>) -> bool {
    match out {
        Ok(_) => true,
        Err(e) => e.typed.is_some() || !e.code.ends_a_look(),
    }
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
        self.ledger
            .record_fill(now_ms(), Some(format!("{selector:?}")));
        let names_a_field = !matches!(selector, Selector::Focused { .. });
        let out = self
            .driving()?
            .set_text(selector, text, ask, None, names_a_field, look_for)
            .await
            .map_err(|e| without_typed_secret(e, text, ask));
        match (out, names_a_field) {
            (Err(e), false) => Err(focused_fill_refusal(e)),
            (other, _) => other,
        }
    }

    /// [`Self::fill_at`] without the keyboard: the text is set on the field
    /// that took the focus at `point`, after what it holds. iOS refuses.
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
