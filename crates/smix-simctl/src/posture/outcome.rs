//! What was read of a foldable after a report was sent to it.

#[cfg(any(target_os = "macos", test))]
use super::{Posture, Readback, describe, read_back};
use crate::displays::Screen;

/// What folding a simulator came to, once the hinge report was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Folded {
    /// The panel the posture lights was read as the lit one after the
    /// report, and that panel tells this posture from the one before.
    Read,
    /// The report was sent on a device already lighting the inner panel:
    /// open and half-open light the same one, so the read cannot tell
    /// which of the two the device is in.
    CannotTell,
    /// The report was sent and the panels were read otherwise.
    ReadOtherwise {
        /// The panels devicectl read.
        screens: Vec<Screen>,
        /// What was read and what was asked.
        why: String,
    },
    /// The report was sent and the panel was not read as lit: why.
    NotRead(String),
}

/// What a report held on a device that already lit the posture's panel
/// came to, from the screens read after the hold.
///
/// Closed is the only posture that lights the outer panel, so reading it
/// lit is a read of closed; the inner panel says open or half-open, not
/// which.
#[cfg(any(target_os = "macos", test))]
pub(super) fn held(posture: Posture, after: Result<Vec<Screen>, String>) -> Folded {
    if !posture.lights_main() {
        return Folded::CannotTell;
    }
    match after {
        Ok(screens) => match read_back(posture, &screens) {
            Readback::Shown => Folded::Read,
            Readback::NotYet | Readback::NotFoldable => Folded::ReadOtherwise {
                why: format!(
                    "the hinge report was sent and the device then shows {}",
                    describe(&screens)
                ),
                screens,
            },
        },
        Err(e) => Folded::NotRead(unreadable("hinge report", &e)),
    }
}

/// Why a report that was sent was not read: devicectl failed.
#[cfg(any(target_os = "macos", test))]
pub(super) fn unreadable(sent: &str, e: &str) -> String {
    format!("the {sent} was sent and the device could not be read afterwards: {e}")
}

/// Why a report that was sent was not read: sending it again failed.
#[cfg(target_os = "macos")]
pub(super) fn not_sent_again(sent: &str, e: &str) -> String {
    format!("the {sent} was sent once, did not show, and could not be sent again: {e}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays::screens;

    const FOLDED: &str = include_str!("../../tests/fixtures/displays/duo-folded.json");
    const UNFOLDED: &str = include_str!("../../tests/fixtures/displays/duo-unfolded.json");

    #[test]
    fn open_and_half_open_held_on_the_inner_panel_cannot_be_told_apart() {
        let unfolded = || Ok(screens(UNFOLDED).unwrap());
        assert_eq!(held(Posture::HalfOpen, unfolded()), Folded::CannotTell);
        assert_eq!(held(Posture::Open, unfolded()), Folded::CannotTell);
    }

    #[test]
    fn closed_held_is_read_from_the_outer_panel() {
        assert_eq!(
            held(Posture::Closed, Ok(screens(FOLDED).unwrap())),
            Folded::Read
        );
        assert_eq!(
            held(Posture::Closed, Ok(screens(UNFOLDED).unwrap())),
            Folded::ReadOtherwise {
                screens: screens(UNFOLDED).unwrap(),
                why: "the hinge report was sent and the device then shows display 3 (inner) lit"
                    .into(),
            }
        );
        assert_eq!(
            held(Posture::Closed, Err("devicectl exited 1".into())),
            Folded::NotRead(
                "the hinge report was sent and the device could not be read afterwards: devicectl exited 1"
                    .into()
            )
        );
    }
}
