//! What was read of the device after a turn, and what the result says
//! of it.

use crate::outcome::Verified;
use crate::outcome::looked::{self, AtDeadline, Stayed};
use crate::outcome::read_from::ReadFrom;
use smix_driver::{Orientation, Turn, looked::Unverified};
use smix_error::Cause;
use smix_runner_wire::{ReadValue, Rect};

/// The last facing read and how the looking ended, and the one before it.
pub(super) type LastLooks = ((String, Stayed), Option<String>);

/// What was read of the device after the turn was sent.
#[derive(Debug)]
pub(super) enum Read {
    /// devicectl read a foldable's lit screen facing the way asked.
    Devicectl,
    /// A foldable's turn was sent and devicectl did not read the facing.
    DevicectlNot(Unverified),
    /// devicectl could not say whether the simulator folds, and the
    /// runner's turn was sent.
    MayFold,
    /// `deviceOrientation` of the iOS runner's `/coordinate-space`, asked
    /// after its turn, as it was last read and whether it stayed the way
    /// asked, beside what the look before read; `None` from a runner
    /// without the route.
    IosRunner(Result<Option<LastLooks>, String>),
    /// The iOS runner read the device back after its turn and refused it:
    /// the orientation the device reported at its last read and at the one
    /// before, in the names a turn is sent in.
    IosRunnerOtherwise {
        read: String,
        previous: Option<String>,
    },
    /// The Android runner's own read of the display's rotation.
    AndroidRunner(Turn),
}

/// Where the read a turn's result stands on was made: devicectl reads a
/// foldable's lit screen, which the runner neither turned nor read; the
/// runner paths read the value the runner that turned the device reads.
/// `MayFold` reads nothing and has no `after`, so its word is never printed
pub(super) fn read_from(read: &Read) -> ReadFrom {
    match read {
        Read::Devicectl | Read::DevicectlNot(_) => ReadFrom::DevicectlDisplay,
        Read::MayFold
        | Read::IosRunner(_)
        | Read::IosRunnerOtherwise { .. }
        | Read::AndroidRunner(_) => ReadFrom::RunnerSetValue,
    }
}

/// The orientation `/coordinate-space` names in `deviceOrientation`.
///
/// The route names the two landscapes as the interface would: a device
/// turned `landscapeLeft`, which is what `/set-orientation` is sent, reads
/// there as `landscapeRight`, and the other way about. `faceUp`, `faceDown`
/// and `unknown` are no orientation a turn asks for.
pub(super) fn turned_to(device_orientation: &str) -> Option<Orientation> {
    match device_orientation {
        "portrait" => Some(Orientation::Portrait),
        "portraitUpsideDown" => Some(Orientation::PortraitUpsideDown),
        "landscapeRight" => Some(Orientation::LandscapeLeft),
        "landscapeLeft" => Some(Orientation::LandscapeRight),
        _ => None,
    }
}

/// The orientation `/set-orientation` names in `read`: the names a turn is
/// sent in, so not swapped as `/coordinate-space`'s are. `faceUp`,
/// `faceDown` and `unknown` are no orientation a turn asks for.
fn sent_as(read: &str) -> Option<Orientation> {
    match read {
        "portrait" => Some(Orientation::Portrait),
        "portraitUpsideDown" => Some(Orientation::PortraitUpsideDown),
        "landscapeLeft" => Some(Orientation::LandscapeLeft),
        "landscapeRight" => Some(Orientation::LandscapeRight),
        _ => None,
    }
}

pub(super) fn turned_otherwise(now: String, why: String) -> Unverified {
    Unverified::differs(Cause::Device, ReadValue::word(now), why)
}

pub(super) fn still_turning(older: String, newer: String, why: String) -> Unverified {
    Unverified::still_changing(why, ReadValue::word(older), ReadValue::word(newer))
}

/// The orientation read after the turn, when one was, and whether it is
/// the one asked for.
pub(super) fn verdict(asked: Orientation, read: Read) -> (Option<&'static str>, Verified) {
    let unread = |why: String| (None, Verified::unread(why));
    match read {
        Read::Devicectl | Read::AndroidRunner(Turn::Read) => {
            (Some(asked.as_wire()), Verified::read_as_asked(&read))
        }
        Read::DevicectlNot(not) => (None, not.into()),
        Read::MayFold => unread(
            "devicectl could not read this simulator's screens, so smix cannot tell whether it \
             folds, and a foldable takes the runner's turn without turning"
                .into(),
        ),
        Read::AndroidRunner(Turn::ReadOtherwise {
            saw,
            rotation,
            previous,
        }) => (None, rotated_otherwise(rotation, previous, &saw).into()),
        Read::IosRunner(Err(e)) => unread(format!(
            "the device's orientation could not be read after the turn: {e}"
        )),
        Read::IosRunnerOtherwise { read, previous } => (
            sent_as(&read).map(|now| now.as_wire()),
            read_back_otherwise(asked, &read, previous.as_ref()).into(),
        ),
        Read::IosRunner(Ok(None)) => unread(
            "this runner has no /coordinate-space route, so the device's orientation was not \
             read after the turn"
                .into(),
        ),
        Read::IosRunner(Ok(Some(((said, Stayed::Stayed), _)))) => {
            (Some(asked.as_wire()), Verified::read_as_asked(&said))
        }
        Read::IosRunner(Ok(Some(((said, Stayed::Lost(times)), previous)))) => {
            let not = facing_otherwise((&said, previous.as_ref()), |at| {
                let now = match at {
                    AtDeadline::Same | AtDeadline::OneLook => format!("it now {}", reads(&said)),
                    AtDeadline::Changed(older) => {
                        looked::read_before_then(facing_named(older), facing_named(&said))
                    }
                };
                let was = format_args!("the runner read the device as {}", asked.as_wire());
                looked::and_did_not_stay(was, times, now)
            });
            (turned_to(&said).map(|now| now.as_wire()), not.into())
        }
        Read::IosRunner(Ok(Some(((said, Stayed::Never), previous)))) => {
            let not = facing_otherwise((&said, previous.as_ref()), |at| {
                let asked = asked.as_wire();
                looked::for_the_bound(match (at, turned_to(&said)) {
                    (AtDeadline::Changed(older), _) => format!(
                        "asked for {asked} and the runner read the device as {}",
                        looked::at_two_looks(facing_named(older), facing_named(&said))
                    ),
                    (AtDeadline::Same | AtDeadline::OneLook, Some(_)) => {
                        format!("asked for {asked} and the runner {}", reads(&said))
                    }
                    (AtDeadline::Same | AtDeadline::OneLook, None) => {
                        format!("the runner {}", reads(&said))
                    }
                })
            });
            (turned_to(&said).map(|now| now.as_wire()), not.into())
        }
    }
}

/// What the Android runner's last two looks at the display's rotation came
/// to, neither being a rotation that stayed as asked.
fn rotated_otherwise(rotation: Option<i64>, previous: Option<i64>, saw: &str) -> Unverified {
    let words = |at: AtDeadline<'_, i64>| {
        let reads = match (at, rotation) {
            (AtDeadline::Changed(older), Some(newer)) => {
                format!("read {}", looked::at_two_looks(older, newer))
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

/// What the iOS runner's own last two reads after its turn came to. As in
/// [`facing_otherwise`], a last word that names no orientation is no read
/// of one.
fn read_back_otherwise(asked: Orientation, read: &String, previous: Option<&String>) -> Unverified {
    let words = |at: AtDeadline<'_, String>| {
        let read = match at {
            AtDeadline::Same | AtDeadline::OneLook => read.clone(),
            AtDeadline::Changed(older) => looked::at_two_looks(older, read),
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

/// What the last two looks at a facing that is not the one asked for came
/// to. A last word that names no orientation is no read of one, and two
/// different words are a device still turning.
fn facing_otherwise(
    (last, previous): (&String, Option<&String>),
    words: impl Fn(AtDeadline<'_, String>) -> String,
) -> Unverified {
    let changed = previous.is_some_and(|older| older != last);
    if turned_to(last).is_none() && !changed {
        return Unverified::unread(words(AtDeadline::Same));
    }
    Unverified::at_the_deadline(
        (last, previous),
        Cause::Device,
        |said| ReadValue::word(facing_named(said)),
        words,
        |a, b| a == b,
    )
}

/// The facing in the words a turn is asked in, or the runner's own word
/// where it names none of them.
fn facing_named(device_orientation: &str) -> &str {
    turned_to(device_orientation).map_or(device_orientation, |o| o.as_wire())
}

/// What the runner reads the device as, from `deviceOrientation`.
fn reads(device_orientation: &str) -> String {
    match turned_to(device_orientation) {
        Some(now) => format!("reads the device as {}", now.as_wire()),
        None => format!("reads the device's orientation as {device_orientation}"),
    }
}

/// Whether the app's frame lies the way the orientation asked for lays a
/// screen: wider than tall for a landscape, taller than wide for a
/// portrait. `None` for a square frame, which lies both ways. Upside down
/// and portrait lay a frame alike, so a frame cannot tell them apart.
pub(super) fn app_turned(asked: Orientation, frame: Rect) -> Option<bool> {
    let wide = match frame.w.partial_cmp(&frame.h)? {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => return None,
    };
    Some(match asked {
        Orientation::LandscapeLeft | Orientation::LandscapeRight => wide,
        Orientation::Portrait | Orientation::PortraitUpsideDown => !wide,
    })
}

/// The result of a turn, with the orientation when one was read and,
/// beside it, the app's frame and whether it lies the way asked.
pub(super) fn turned(
    device: crate::outcome::Device,
    now: Option<&'static str>,
    verified: Verified,
    from: ReadFrom,
    app: Option<(Orientation, Option<Rect>)>,
) -> crate::outcome::Outcome {
    let result = crate::outcome::changes::SIM_ORIENTATION.done(Some(device), verified, from);
    let Some(now) = now else {
        return result;
    };
    let mut after = crate::outcome::fields!({ "orientation": now });
    if let Some((asked, frame)) = app {
        let turned = frame.and_then(|frame| app_turned(asked, frame));
        after.insert("appFrame".into(), serde_json::json!(frame));
        after.insert("appTurned".into(), serde_json::json!(turned));
    }
    result.after(&after)
}

#[cfg(test)]
mod tests;
