//! The tap that gives an Android field the focus, by its selector or at a
//! place, and what the requests after it say the field is.

use std::time::Duration;

use smix_runner_client::input_text_fits;
use smix_runner_wire::typed::{TappedSaid, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::android::AndroidDriver;
use crate::android_aim::{FocusRect, place_now, resolve_rect_with_implicit_wait};
use crate::android_input::How;
use crate::field_first::FieldSelection;
use crate::looked::TYPED;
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
        let mut tapped = TappedField::after_tap(crate::Platform::Android, identity).await;
        if !found {
            tapped.said = TappedSaid::NotFoundAgain;
        }
        Ok(AndroidFieldTap { rect, tapped })
    }

    /// Tap `point`, unless `tap` says the caller did, and put `text` in the
    /// field that took the focus there, named to the runner by a box of no
    /// size at that place: the runner goes on only when the focused field's
    /// own box holds the point.
    pub(crate) async fn enter_text_at(
        &self,
        point: (f64, f64),
        text: &str,
        how: How<'_>,
        tap: crate::PlaceTap,
    ) -> Result<TypedRead, ExpectationFailure> {
        let (nx, ny) = point;
        let place = Selector::Point { nx, ny };
        let field = FieldSelection::new(&place, None);
        if how.clear_first {
            let typing = format!("{}: input_text failed", how.entry.verb());
            self.told(&typing, input_text_fits(text, &TYPED, None))
                .await?;
        }
        if tap == crate::PlaceTap::Make {
            crate::Driver::tap_at_norm_coord(self, nx, ny).await?;
        }
        let at = AndroidFieldTap {
            rect: (nx, ny, 0.0, 0.0),
            tapped: TappedField::after_tap(crate::Platform::Android, None).await,
        };
        let (read, _) = self.enter_after_tap(&field, text, &at, &how).await?;
        Ok(read)
    }
}
