//! A fill aimed at a place on the screen rather than at an element.

use super::typing::placed;
use crate::field_first::FieldSelection;
use crate::tapped_field::TappedField;
use crate::*;

impl IosDriver {
    /// Tap `point`, unless `tap` says the caller did, and fill the field that
    /// took the focus there, named to the runner by that place alone. There is
    /// no field to look for again, so the reading is the runner's; iOS enters
    /// text only by typing it.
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
            return Err(Self::set_text_refused());
        }
        let (nx, ny) = point;
        let ask = &self.in_client_mode(ask);
        let place = Selector::Point { nx, ny };
        let field = FieldSelection::new(&place, None);
        let target = Some(placed([nx, ny]));
        let tapped = match tap {
            PlaceTap::Make => {
                Driver::tap_at_norm_coord(self, nx, ny).await?;
                TappedField::after_tap(Platform::Ios, target).await
            }
            PlaceTap::Made => TappedField::sent(target),
        };
        let Some(answer) = self
            .fill_judged(&field, text, ask, clear_first, &tapped)
            .await?
        else {
            return Ok(TypedRead::unread("nothing was typed"));
        };
        crate::typed::read_of("fill", "/fill", Some(&place), answer, ask, tapped.said)
    }
}
