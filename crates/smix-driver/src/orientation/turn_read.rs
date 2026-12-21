//! What was read of the device after a turn, as every surface judges it.

use super::{Orientation, Turn};
use crate::looked::{AtDeadline, Unverified, at_two_looks};
use smix_error::Cause;
use smix_runner_client::TurnAnswer;
use smix_runner_wire::ReadValue;

/// What a turn read of the device: `Err` says why it is not verified.
pub type TurnRead = Result<(), Unverified>;

/// Why a turn of a simulator devicectl could not describe is not read: it
/// may fold, and a foldable takes the runner's turn without turning.
pub const MAY_FOLD: &str = "devicectl could not read this simulator's screens, so smix cannot tell \
                            whether it folds, and a foldable takes the runner's turn without turning";

/// What the iOS runner answered to a turn to `asked`: its `ok` is its own
/// read of the device as asked.
pub fn of_ios_runner(asked: Orientation, answer: TurnAnswer) -> TurnRead {
    match answer {
        TurnAnswer::Turned => Ok(()),
        TurnAnswer::ReadOtherwise { read, previous } => {
            Err(read_back_otherwise(asked, &read, previous.as_ref()))
        }
    }
}

/// What the Android runner read of the display's rotation after its turn.
pub fn of_android_runner(turn: Turn) -> TurnRead {
    match turn {
        Turn::Read => Ok(()),
        Turn::ReadOtherwise {
            saw,
            rotation,
            previous,
        } => Err(rotated_otherwise(rotation, previous, &saw)),
    }
}

/// The orientation `/set-orientation` names in `read`: the names a turn is
/// sent in, so not swapped as `/coordinate-space`'s are. `faceUp`,
/// `faceDown` and `unknown` are no orientation a turn asks for.
pub fn sent_as(read: &str) -> Option<Orientation> {
    match read {
        "portrait" => Some(Orientation::Portrait),
        "portraitUpsideDown" => Some(Orientation::PortraitUpsideDown),
        "landscapeLeft" => Some(Orientation::LandscapeLeft),
        "landscapeRight" => Some(Orientation::LandscapeRight),
        _ => None,
    }
}

/// A foldable's turn whose lit screen devicectl read facing `now`, as `why` says.
pub fn turned_otherwise(now: String, why: String) -> Unverified {
    Unverified::differs(Cause::Device, ReadValue::word(now), why)
}

/// A foldable's turn whose facing devicectl read as two things at its last two looks.
pub fn still_turning(older: String, newer: String, why: String) -> Unverified {
    Unverified::still_changing(why, ReadValue::word(older), ReadValue::word(newer))
}

/// What the Android runner's last two looks at the display's rotation came
/// to, neither being a rotation that stayed as asked.
pub fn rotated_otherwise(rotation: Option<i64>, previous: Option<i64>, saw: &str) -> Unverified {
    let words = |at: AtDeadline<'_, i64>| {
        let reads = match (at, rotation) {
            (AtDeadline::Changed(older), Some(newer)) => {
                format!("read {}", at_two_looks(older, newer))
            }
            (AtDeadline::Changed(_) | AtDeadline::Same | AtDeadline::OneLook, _) => {
                "reads otherwise".to_owned()
            }
        };
        format!("the turn was made and the display's rotation {reads}: {saw}")
    };
    let Some(last) = rotation else {
        return Unverified::unread(format!(
            "the turn was made and the display's rotation was not read: {saw}"
        ));
    };
    Unverified::at_the_deadline(
        (&last, previous.as_ref()),
        Cause::Device,
        |rotation| ReadValue::of((*rotation).into()),
        words,
        |a, b| a == b,
    )
}

/// What the iOS runner's own last two reads after its turn came to. A last
/// word that names no orientation is no read of one.
pub fn read_back_otherwise(
    asked: Orientation,
    read: &String,
    previous: Option<&String>,
) -> Unverified {
    let words = |at: AtDeadline<'_, String>| {
        let read = match at {
            AtDeadline::Same | AtDeadline::OneLook => read.clone(),
            AtDeadline::Changed(older) => at_two_looks(older, read),
        };
        format!(
            "asked for {} and the runner read the device back as {read} after the turn",
            asked.as_wire()
        )
    };
    let changed = previous.is_some_and(|older| older != read);
    if sent_as(read).is_none() && !changed {
        return Unverified::unread(words(AtDeadline::Same));
    }
    Unverified::at_the_deadline(
        (read, previous),
        Cause::Device,
        |read| ReadValue::word(read),
        words,
        |a, b| a == b,
    )
}
