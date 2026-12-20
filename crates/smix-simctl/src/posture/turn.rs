//! Turning a foldable simulator, which a runner's turn does not move.

#[cfg(target_os = "macos")]
use super::outcome;
#[cfg(target_os = "macos")]
use super::{POLL, RESEND, SHOWS_WITHIN};
use crate::displays::read_screens;
use crate::{DeviceControlError, SimctlClient};
#[cfg(any(target_os = "macos", test))]
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;

/// Which way the lit screen faces, in devicectl's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    /// Upright.
    Portrait,
    /// Upside down.
    PortraitUpsideDown,
    /// Turned so the device's left edge is down.
    LandscapeLeft,
    /// Turned so the device's right edge is down.
    LandscapeRight,
}

impl Facing {
    /// devicectl's `currentDeviceOrientation` for this facing.
    pub fn devicectl_name(self) -> &'static str {
        match self {
            Facing::Portrait => "portrait",
            Facing::PortraitUpsideDown => "portraitUpsideDown",
            Facing::LandscapeLeft => "landscapeLeft",
            Facing::LandscapeRight => "landscapeRight",
        }
    }
}

/// The orientation-picker value that faces the lit screen `facing`.
///
/// The picker names the orientation of the whole device, and devicectl
/// measures against the lit screen, which on an unfolded Duo is the inner
/// panel, a quarter turn from the body. Read on sim-smix-duo (iOS 27.1)
/// 2026-10-31: folded, the names hold as they are; unfolded, `portrait`
/// faces the panel landscape-right, `landscape-left` portrait and
/// `landscape-right` upside down. `portrait-upside-down` changes nothing
/// in either posture, so the facing it would give is out of reach: `None`.
pub fn picker_value(folded: bool, facing: Facing) -> Option<&'static str> {
    match (folded, facing) {
        (true, Facing::Portrait) => Some("portrait"),
        (true, Facing::LandscapeLeft) => Some("landscape-left"),
        (true, Facing::LandscapeRight) => Some("landscape-right"),
        (true, Facing::PortraitUpsideDown) => None,
        (false, Facing::Portrait) => Some("landscape-left"),
        (false, Facing::PortraitUpsideDown) => Some("landscape-right"),
        (false, Facing::LandscapeRight) => Some("portrait"),
        (false, Facing::LandscapeLeft) => None,
    }
}

/// What turning a foldable came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turned {
    /// The lit screen faces the way asked.
    Done,
    /// The turn was sent and devicectl read a different facing.
    ReadOtherwise {
        /// The facing as reported by devicectl.
        now: String,
        /// What was read and what was asked.
        why: String,
    },
    /// The turn was sent and devicectl read two facings at the last two
    /// looks, neither of them the one asked for.
    StillChanging {
        /// The facing devicectl reported at the look before the last.
        older: String,
        /// The facing devicectl reported last.
        newer: String,
        /// What was read and what was asked.
        why: String,
    },
    /// The turn was sent and devicectl did not read the facing: why.
    NotRead(String),
    /// The device has one screen; turning it is the runner's business.
    NotFoldable,
    /// devicectl could not say how many screens the device has (an Xcode
    /// without `devicectl device info displays`); the device was not
    /// touched, and turning it is left to the runner as before.
    CannotTell,
}

impl SimctlClient {
    /// Turn a foldable simulator so its lit screen faces `facing`.
    ///
    /// On an iPhone Duo `XCUIDevice.orientation` is taken and nothing
    /// turns, folded or not (measured 2026-10-31: the app's frame and the
    /// panel's rotation stayed put for all four values). Device Hub's
    /// orientation picker does turn it, so this sends what the picker
    /// sends and waits until devicectl reads the facing back.
    ///
    /// A device with one screen returns [`Turned::NotFoldable`] without
    /// touching it, and one devicectl cannot describe [`Turned::CannotTell`].
    ///
    /// A turn that was sent and does not show within fifteen seconds is
    /// [`Turned::ReadOtherwise`], [`Turned::StillChanging`] or
    /// [`Turned::NotRead`].
    ///
    /// # Errors
    ///
    /// [`DeviceControlError::Posture`] when the facing cannot be reached
    /// in the current posture or the device's HID service cannot be:
    /// nothing was sent.
    ///
    /// Since smix 20.1.0.
    pub async fn turn_foldable(
        &self,
        udid: &str,
        facing: Facing,
    ) -> Result<Turned, DeviceControlError> {
        let Ok(screens) = read_screens(udid).await else {
            return Ok(Turned::CannotTell);
        };
        if screens.len() <= 1 {
            return Ok(Turned::NotFoldable);
        }
        let refuse = |detail: String| DeviceControlError::Posture {
            udid: udid.to_string(),
            posture: facing.devicectl_name(),
            detail,
        };
        let folded = screens.iter().any(|s| s.active && s.primary);
        let Some(value) = picker_value(folded, facing) else {
            return Err(refuse(format!(
                "a foldable {} cannot face that way: Device Hub's orientation picker has no setting for it",
                if folded { "folded" } else { "unfolded" }
            )));
        };
        self.send_orientation_and_wait(udid, value, facing)
            .await
            .map_err(refuse)
    }

    #[cfg(target_os = "macos")]
    async fn send_orientation_and_wait(
        &self,
        udid: &str,
        value: &str,
        facing: Facing,
    ) -> Result<Turned, String> {
        const SENT: &str = "orientation report";
        let session = crate::posture_sys::HidSession::open(udid)?;
        let report = crate::posture_sys::Control::Orientation(value);
        session.send(&report)?;
        // from here the report has been sent: what follows is an answer
        let started = Instant::now();
        let mut sent = started;
        let mut sends = 1u32;
        let mut seen = Readings::default();
        let mut previous = None;
        loop {
            let json = match crate::displays::read_displays_json(udid).await {
                Ok(json) => json,
                Err(e) => return Ok(Turned::NotRead(outcome::unreadable(SENT, &e.to_string()))),
            };
            let now = crate::displays::device_orientation(&json);
            seen.note(started.elapsed(), now.as_deref());
            if now.as_deref() == Some(facing.devicectl_name()) {
                return Ok(Turned::Done);
            }
            if started.elapsed() >= SHOWS_WITHIN {
                let why = format!(
                    "the orientation report `{value}` was sent and after {} s devicectl reads {} \
                     (sent {sends} times; it read {})",
                    SHOWS_WITHIN.as_secs(),
                    now.as_deref().unwrap_or("no orientation"),
                    seen.describe()
                );
                return Ok(at_the_bound(why, now, previous.flatten()));
            }
            previous = Some(now);
            if sent.elapsed() >= RESEND {
                if let Err(e) = session.send(&report) {
                    return Ok(Turned::NotRead(outcome::not_sent_again(SENT, &e)));
                }
                sends += 1;
                sent = Instant::now();
            }
            tokio::time::sleep(POLL).await;
        }
    }

    #[cfg(not(target_os = "macos"))]
    async fn send_orientation_and_wait(
        &self,
        _: &str,
        _: &str,
        _: Facing,
    ) -> Result<Turned, String> {
        Err("turning a simulator needs macOS".into())
    }
}

#[cfg(any(target_os = "macos", test))]
fn at_the_bound(why: String, now: Option<String>, previous: Option<String>) -> Turned {
    match (now, previous) {
        (Some(now), Some(older)) if older == now => Turned::ReadOtherwise { now, why },
        (Some(newer), Some(older)) => Turned::StillChanging { older, newer, why },
        (Some(_), None) => Turned::NotRead(format!(
            "{why}; the look before the last read none, so whether it still turns is not known"
        )),
        (None, _) => Turned::NotRead(why),
    }
}

/// What devicectl read while a turn was awaited: each change of reading,
/// with when it was first read, so a failed turn shows whether the device
/// never moved, moved elsewhere, or could not be read.
#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
struct Readings(Vec<(Duration, Option<String>)>);

#[cfg(any(target_os = "macos", test))]
impl Readings {
    fn note(&mut self, at: Duration, now: Option<&str>) {
        if self.0.last().map(|(_, r)| r.as_deref()) != Some(now) {
            self.0.push((at, now.map(str::to_string)));
        }
    }

    fn describe(&self) -> String {
        self.0
            .iter()
            .map(|(at, r)| {
                format!(
                    "{} from {:.1} s",
                    r.as_deref().unwrap_or("nothing"),
                    at.as_secs_f64()
                )
            })
            .collect::<Vec<_>>()
            .join(", then ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_keep_each_change_and_when() {
        let mut r = Readings::default();
        r.note(Duration::from_millis(100), Some("landscapeRight"));
        r.note(Duration::from_millis(200), Some("landscapeRight"));
        r.note(Duration::from_millis(4300), None);
        r.note(Duration::from_millis(5000), Some("portrait"));
        assert_eq!(
            r.describe(),
            "landscapeRight from 0.1 s, then nothing from 4.3 s, then portrait from 5.0 s"
        );
    }

    #[test]
    fn readings_that_never_change_are_one_entry() {
        let mut r = Readings::default();
        for ms in [0, 100, 200, 15000] {
            r.note(Duration::from_millis(ms), Some("landscapeRight"));
        }
        assert_eq!(r.describe(), "landscapeRight from 0.0 s");
    }

    #[test]
    fn the_picker_value_depends_on_whether_the_device_is_folded() {
        assert_eq!(picker_value(true, Facing::Portrait), Some("portrait"));
        assert_eq!(
            picker_value(false, Facing::Portrait),
            Some("landscape-left")
        );
        assert_eq!(
            picker_value(false, Facing::LandscapeRight),
            Some("portrait")
        );
        assert_eq!(picker_value(true, Facing::PortraitUpsideDown), None);
        assert_eq!(picker_value(false, Facing::LandscapeLeft), None);
    }

    #[test]
    fn a_turn_at_its_bound_distinguishes_a_word_from_no_read() {
        assert_eq!(
            at_the_bound(
                "w".into(),
                Some("landscapeLeft".into()),
                Some("landscapeLeft".into())
            ),
            Turned::ReadOtherwise {
                now: "landscapeLeft".into(),
                why: "w".into()
            },
        );
        assert_eq!(
            at_the_bound("w".into(), None, None),
            Turned::NotRead("w".into())
        );
    }

    #[test]
    fn two_facings_at_the_last_two_looks_are_still_changing() {
        let word = |word: &str| Some(word.to_owned());
        let came_to = |now, previous| at_the_bound("w".into(), now, previous);
        assert_eq!(
            came_to(word("portrait"), word("portrait")),
            Turned::ReadOtherwise {
                now: "portrait".into(),
                why: "w".into()
            }
        );
        assert_eq!(
            came_to(word("portrait"), word("landscapeLeft")),
            Turned::StillChanging {
                older: "landscapeLeft".into(),
                newer: "portrait".into(),
                why: "w".into()
            }
        );
        let once = "w; the look before the last read none, so whether it still turns is not known";
        assert_eq!(
            came_to(word("portrait"), None),
            Turned::NotRead(once.into())
        );
        assert_eq!(came_to(None, word("portrait")), Turned::NotRead("w".into()));
    }
}
