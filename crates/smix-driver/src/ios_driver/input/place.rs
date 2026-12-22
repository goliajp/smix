//! A fill aimed at a place on the screen rather than at an element.

use super::typing::placed;
use crate::field_first::FieldSelection;
use crate::tapped_field::TappedField;
use crate::*;
use smix_input::platform_refusal::{TYPE_INSTEAD, TYPED_ONLY};

impl IosDriver {
    /// Tap `point`, unless `tap` says the caller did, and fill the field that
    /// took the focus there, named to the runner by that place alone. There is
    /// no field to look for again, so the reading is the runner's; iOS enters
    /// text only by typing it. Forced key events append and clear nothing.
    pub async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &TypedAsk,
        clear_first: bool,
        entry: Entry,
        tap: PlaceTap,
    ) -> Result<TypedRead, ExpectationFailure> {
        if entry == Entry::Set {
            return Err(platform_refusal::refused(TYPED_ONLY, TYPE_INSTEAD));
        }
        let (nx, ny) = point;
        let ask = &self.in_client_mode(ask);
        // forced keys go to whatever holds the focus, which need not be the
        // field at the place: they add to it and delete nothing
        let clear_first = clear_first && !ask.key_events;
        let place = Selector::Point { nx, ny };
        let field = FieldSelection::new(&place, None);
        if tap == PlaceTap::Make {
            Driver::tap_at_norm_coord(self, nx, ny).await?;
        }
        let tapped = TappedField::at_place(Platform::Ios, tap, placed([nx, ny])).await;
        let Some(answer) = self
            .fill_judged(&field, text, ask, clear_first, &tapped)
            .await?
        else {
            return Ok(TypedRead::unread("nothing was typed"));
        };
        crate::typed::read_of("fill", "/fill", Some(&place), answer, ask, tapped.said)
    }
}
