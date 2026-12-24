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
    /// what names the field names another element too, so the runner goes by
    /// the place it is given
    shared: bool,
    /// the number the runner answered the focus tap with for what it noted
    /// under the point, sent back with each typing request
    pub(crate) field_note: Option<u64>,
}

impl AndroidFieldTap {
    /// The target once a clear left the field at `cleared`: emptying it can
    /// move it. The point that was tapped is kept while that frame holds it,
    /// since the middle of the frame can be under another field.
    pub(crate) fn after_clear(&self, cleared: Option<FocusRect>) -> Option<Self> {
        let (x, y, w, h) = cleared.filter(|_| self.shared)?;
        let holds = |[px, py]: [f64; 2]| (x..=x + w).contains(&px) && (y..=y + h).contains(&py);
        let identity = self.tapped.identity.clone().map(|named| match named.point {
            Some(point) if holds(point) => named,
            _ => named.with_point([x + w / 2.0, y + h / 2.0]),
        });
        Some(Self {
            rect: (x, y, w, h),
            tapped: TappedField {
                identity,
                said: self.tapped.said,
                withheld: self.tapped.withheld,
                inputs: self.tapped.inputs.clone(),
            },
            shared: true,
            field_note: self.field_note,
        })
    }
}

impl AndroidDriver {
    /// Tap `field` for focus. An element with no name, whose name another
    /// field has too, or that is no field and has another element's name, is
    /// judged by its place, and it can move when
    /// the keyboard comes up, so its place is read once more after the tap;
    /// when that reading does not find it, the place it was tapped at is kept
    /// and said to be that. Where the name, that reading's for an element
    /// that had none, names no field and is another element's, the target is
    /// a box of no size at that place, with no name: the element's own box
    /// can overlap the other one.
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
        let (bx, by, bw, bh) = aim.field_box;
        let sent = self
            .runner()
            .tap_at_norm_coord_noting(nx, ny, [bx, by, bw, bh], aim.field_root.map(Into::into))
            .await;
        let landed = self
            .told(&format!("{verb}: focus tap failed"), sent)
            .await?;
        let unnamed = aim.identity.is_none();
        let place_tells = aim.shared || unnamed;
        let now = if place_tells {
            place_now(self, field.target(), field.include).await
        } else {
            None
        };
        let found = now.is_some();
        let (point, rect, seen, seen_withheld, seen_shared) = match now {
            Some(now) => (now.point, now.rect, now.identity, now.withheld, now.shared),
            None => (aim.point, aim.rect, None, None, false),
        };
        // the reading the name came from says whether its name is shared
        let name_shared = if aim.identity.is_some() {
            aim.shared
        } else {
            seen_shared
        };
        let withheld = aim.withheld.or(seen_withheld.filter(|_| unnamed));
        let (rect, named) = match withheld {
            Some(_) => ((point.0, point.1, 0.0, 0.0), None),
            None => (rect, aim.identity.or(seen)),
        };
        let identity = named.map(|named| named.with_point([point.0, point.1]).shared(name_shared));
        let mut tapped = TappedField::after_tap(crate::Platform::Android, identity).await;
        tapped.withheld = withheld;
        tapped.inputs = aim.inputs;
        if place_tells && !found {
            tapped.said = TappedSaid::NotFoundAgain;
        }
        Ok(AndroidFieldTap {
            rect,
            tapped,
            shared: aim.shared || withheld.is_some(),
            field_note: landed.field_note,
        })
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
        let field_note = match tap {
            crate::PlaceTap::Make => self.tap_at_point_noting(nx, ny).await?,
            crate::PlaceTap::Made => None,
        };
        let at = AndroidFieldTap {
            rect: (nx, ny, 0.0, 0.0),
            tapped: TappedField::after_tap(crate::Platform::Android, None).await,
            shared: false,
            field_note,
        };
        let (read, _) = self.enter_after_tap(&field, text, &at, &how).await?;
        Ok(read)
    }
}
