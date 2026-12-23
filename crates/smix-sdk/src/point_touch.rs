//! Touches aimed at a place rather than an element.

use smix_driver::{PlaceTap, ScreenAtTouch, TypedAsk, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::set_text::{keys_went_out, target_said, without_typed_secret};
use crate::{App, now_ms};

impl App {
    /// Tap at normalized (nx, ny) coordinates — escape hatch for
    /// coord-based maestro yaml port and other no-a11y-semantic
    /// scenarios. (nx, ny) MUST be in [0, 1] (normalized to viewport).
    ///
    /// **Escape hatch**: the Selector surface still forbids xpath/coord
    /// — this method is NOT a Selector, it is the direct
    /// Apple-native-event-chain wire entry. Typing at a place is
    /// [`Self::fill_at`]; `anchor_at_coord` is intentionally NOT
    /// provided.
    ///
    /// Prefer `tap(&selector)` for any path with a11y semantic. Use this
    /// only for yaml-port edge cases (e.g. maestro `point: "X%,Y%"`).
    /// It waits for the screen to stop moving first, and the answer says
    /// what the screen was doing when the touch went.
    pub async fn tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        self.ledger.record_tap_at_coord(now_ms(), nx, ny);
        self.driving()?.tap_at_norm_coord(nx, ny).await
    }

    /// Double-tap at a viewport-normalized coordinate.
    ///
    /// The counterpart of [`Self::tap_at_coord`] for the verbs that
    /// reach a place rather than an element: OCR returns a box and an
    /// anchor plus a shift returns a point, and neither is a node to
    /// hand to `double_tap`.
    pub async fn double_tap_at_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        self.ledger.record_tap_at_coord(now_ms(), nx, ny);
        self.driving()?.double_tap_at_norm_coord(nx, ny).await
    }

    /// Long-press at a viewport-normalized coordinate. See
    /// [`Self::double_tap_at_coord`].
    pub async fn long_press_at_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<ScreenAtTouch, ExpectationFailure> {
        self.ledger.record_tap_at_coord(now_ms(), nx, ny);
        self.driving()?
            .long_press_at_norm_coord(nx, ny, duration_ms)
            .await
    }

    /// Tap the viewport-normalized `point` and put `text` in the field that
    /// took the focus there, in place of what it holds, as a fill that names
    /// its field does. By default the focused field's frame must contain the
    /// point, or nothing is cleared or typed, and the reading is matched only
    /// when the runner said it does. On iOS, forced key events can go to another
    /// field, and the result is then unread. A caller that has tapped the
    /// place itself passes what [`PlaceTap::made`] gives once its wait is
    /// over, and nothing taps it again.
    pub async fn fill_at(
        &self,
        point: (f64, f64),
        text: &str,
        ask: &TypedAsk,
        tap: PlaceTap,
    ) -> Result<TypedRead, ExpectationFailure> {
        self.enter_at(point, text, ask, smix_driver::Entry::Type, tap)
            .await
    }

    pub(crate) async fn enter_at(
        &self,
        (nx, ny): (f64, f64),
        text: &str,
        ask: &TypedAsk,
        entry: smix_driver::Entry,
        tap: PlaceTap,
    ) -> Result<TypedRead, ExpectationFailure> {
        let at = now_ms();
        let verb = match entry {
            smix_driver::Entry::Type => "fill_at",
            smix_driver::Entry::Set => "set_text_at",
        };
        let out = match self.driving() {
            Ok(driver) => driver.fill_at((nx, ny), text, ask, true, entry, tap).await,
            Err(failure) => Err(failure),
        };
        if keys_went_out(&out) {
            let place = Selector::Point { nx, ny };
            self.ledger
                .record_fill(at, Some(target_said(&place, text, ask)));
        }
        let out = without_typed_secret(out, text, ask);
        self.note_typed(verb, &out);
        out
    }
}
