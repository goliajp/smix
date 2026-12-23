//! The read-back a result's `verified` came from, when the device can
//! undo its answer: see [`crate::outcome::read_once`].

use super::Outcome;
use crate::outcome::read_once::{Platform, ReadOnceAt};

impl Outcome {
    /// The read-back `verified` came from, one whose answer can be undone,
    /// on the platform of the device the result names. A command that can
    /// be driven without a device says its platform with
    /// [`Self::read_at_on`]; only `system-popup-action` comes here with
    /// neither, and its result then does not say `readOnce`.
    pub(crate) fn read_at(mut self, at: impl Into<Option<ReadOnceAt>>) -> Self {
        self.read_once = at.into().map(|at| (at, None));
        self
    }

    /// [`Self::read_at`] on `on`, for a command that knows it without a device.
    pub(crate) fn read_at_on(mut self, at: ReadOnceAt, on: Platform) -> Self {
        self.read_once = Some((at, Some(on)));
        self
    }
}
