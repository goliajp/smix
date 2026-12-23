use crate::*;

impl App {
    /// Swipe one gesture anchored at an element: the gesture starts from
    /// the selector's resolved centroid instead of the viewport centre.
    ///
    /// The anchor is looked for for `look_for`, zero being one look, then
    /// [`Self::swipe_at_coord`].
    /// [`Self::swipe_once`] and [`Self::scroll_screen`] always start at
    /// the viewport centre; this is how a caller says "drag this row".
    ///
    /// `direction` is the way the finger travels from the anchor, as in
    /// [`Self::swipe_once`]: `Left` drags the row toward the left edge.
    pub async fn swipe_from(
        &self,
        direction: SwipeDirection,
        from: &Selector,
        look_for: Duration,
    ) -> Result<(), ExpectationFailure> {
        let start = smix_driver::locate_for(self.driving()?, from, look_for)
            .await
            .map_err(|mut e| {
                e.message = format!("swipe_from({direction}): {}", e.message);
                e.hint = Some(
                    "the anchor must be on screen and have a non-empty frame; \
                     use swipe_once() for a viewport-centred swipe"
                        .into(),
                );
                e
            })?;
        self.swipe_at_coord(start, direction.finger_end_from(start))
            .await
    }
}
