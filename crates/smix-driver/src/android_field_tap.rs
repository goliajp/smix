//! The tap that gives an Android field the focus, and what the requests
//! after it say the field is.

use std::time::Duration;

use smix_runner_wire::typed::{TappedSaid, TypedAsk};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::android::AndroidDriver;
use crate::android_aim::{FocusRect, place_now, resolve_rect_with_implicit_wait};
use crate::field_first::FieldSelection;
use crate::tapped_field::TappedField;

pub(crate) struct AndroidFieldTap {
    pub(crate) rect: FocusRect,
    pub(crate) tapped: TappedField,
}

impl AndroidDriver {
    /// Tap `field` for focus. An element with no name is judged by its
    /// place alone, and it can move when the keyboard comes up, so its
    /// place is read once more after the tap; when that reading does not
    /// find it, the place it was tapped at is kept and said to be that.
    pub(crate) async fn tap_text_field(
        &self,
        verb: &str,
        field: &FieldSelection<'_>,
        ask: &TypedAsk,
        look_for: Duration,
    ) -> Result<AndroidFieldTap, ExpectationFailure> {
        let aim = resolve_rect_with_implicit_wait(self, field.target(), field.include, look_for)
            .await
            .map_err(|e| field.say_failure(e))?;
        let (nx, ny) = aim.point;
        let sent = self.runner().tap_at_norm_coord(nx, ny).await;
        self.told(&format!("{verb}: focus tap failed"), sent)
            .await?;
        let now = match aim.identity {
            Some(named) => Some((aim.rect, Some(named))),
            None => place_now(self, field.target(), field.include).await,
        };
        let found = now.is_some();
        let (rect, identity) = now.unwrap_or((aim.rect, None));
        let mut tapped =
            TappedField::after_tap(crate::Platform::Android, self.runner(), identity, ask).await;
        if !found {
            tapped.said = TappedSaid::NotFoundAgain;
        }
        Ok(AndroidFieldTap { rect, tapped })
    }
}
