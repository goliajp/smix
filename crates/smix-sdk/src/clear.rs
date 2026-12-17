//! Emptying a field.

use smix_driver::{Cleared, TypedAsk};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;
use std::time::Duration;

use crate::App;

impl App {
    /// Clear the field `selector` names, looked for for `look_for` (zero is
    /// one look), or the focused one, which is not looked for: what it held
    /// before, and whether it read empty after.
    pub async fn clear(
        &self,
        selector: &Selector,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        self.clear_with(selector, &TypedAsk::default(), look_for)
            .await
    }

    /// [`Self::clear`], with what [`Self::fill_with`] takes: `ask.key_events`
    /// sends this one clear in key-events mode, and a failure of one whose
    /// `ask.secret` is set gives lengths only.
    pub async fn clear_with(
        &self,
        selector: &Selector,
        ask: &TypedAsk,
        look_for: Duration,
    ) -> Result<Cleared, ExpectationFailure> {
        self.driving()?.clear(selector, ask, None, look_for).await
    }
}
