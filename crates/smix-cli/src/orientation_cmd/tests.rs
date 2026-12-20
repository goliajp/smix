use super::*;
use crate::outcome::held::{devices, held};
use crate::outcome::looked::Stayed;
use smix_driver::Turn;
use smix_error::Cause;
use smix_runner_wire::{ReadOutcome, ReadValue};

/// The facing `said` at the last two looks.
fn read_twice(said: &str, how: Stayed) -> Read {
    Read::IosRunner(Ok(Some(((said.to_owned(), how), Some(said.to_owned())))))
}

/// Everything a turn can be followed by; `route` is what
/// `/coordinate-space` would name the orientation asked for.
pub(super) fn reads(route: &str) -> Vec<(Read, bool)> {
    let said = read_twice;
    let mut reads = vec![
        (Read::Devicectl, true),
        (
            Read::DevicectlNot(turned_otherwise(
                "landscapeLeft".into(),
                "devicectl reads landscapeLeft".into(),
            )),
            false,
        ),
        (
            Read::DevicectlNot(Unverified::unread("devicectl did not answer")),
            false,
        ),
        (Read::MayFold, false),
        (Read::IosRunner(Err("connection refused".into())), false),
        (Read::IosRunner(Ok(None)), false),
        (read_back_twice("faceUp"), false),
        (Read::AndroidRunner(Turn::Read), true),
        (rotated_twice("the display stayed"), false),
    ];
    for name in [
        "portrait",
        "portraitUpsideDown",
        "landscapeRight",
        "landscapeLeft",
    ] {
        let how = if name == route {
            Stayed::Stayed
        } else {
            Stayed::Never
        };
        reads.push((said(name, how), name == route));
    }
    let other = if route == "portrait" {
        "landscapeLeft"
    } else {
        "portrait"
    };
    reads.extend([
        (said("faceUp", Stayed::Never), false),
        (said("", Stayed::Never), false),
        (said(other, Stayed::Lost(1)), false),
        (said("faceUp", Stayed::Lost(2)), false),
    ]);
    for (read, _) in &reads {
        // a variant added to either enum stops this compiling
        match read {
            Read::Devicectl
            | Read::DevicectlNot(_)
            | Read::MayFold
            | Read::IosRunner(_)
            | Read::IosRunnerOtherwise { .. }
            | Read::AndroidRunner(Turn::Read | Turn::ReadOtherwise { .. }) => {}
        }
    }
    reads
}

#[test]
fn every_turn_ends_in_a_result_whatever_was_read_of_the_device() {
    let (mut built, mut as_asked, mut asked_for) = (0, 0, 0);
    for asked in [
        Orientation::Portrait,
        Orientation::PortraitUpsideDown,
        Orientation::LandscapeLeft,
        Orientation::LandscapeRight,
    ] {
        let route = match asked {
            Orientation::Portrait => "portrait",
            Orientation::PortraitUpsideDown => "portraitUpsideDown",
            Orientation::LandscapeLeft => "landscapeRight",
            Orientation::LandscapeRight => "landscapeLeft",
        };
        asked_for += 1;
        for device in devices() {
            for (read, yes) in reads(route) {
                let at = format!("{asked:?} {device:?} {read:?}");
                let device = device.clone();
                held("sim orientation", yes, &at, || {
                    let from = read_from(&read);
                    let (now, verified) = verdict(asked, read);
                    read::turned(device, now, verified, from, None)
                });
                built += 1;
                as_asked += usize::from(yes);
            }
        }
    }
    assert_eq!(asked_for, 4);
    assert_eq!(built, 4 * 4 * 17);
    assert_eq!(as_asked, 4 * 4 * 3);
}

#[test]
fn a_turn_is_verified_only_by_a_read_that_agrees() {
    let asked = Orientation::LandscapeLeft;
    let ios = |read: Result<Option<(&str, Stayed)>, &str>| {
        verdict(
            asked,
            Read::IosRunner(
                read.map(|s| s.map(|(s, how)| ((s.to_owned(), how), Some(s.to_owned()))))
                    .map_err(str::to_owned),
            ),
        )
    };
    // the route names a device turned landscapeLeft as the interface does
    assert_eq!(
        ios(Ok(Some(("landscapeRight", Stayed::Stayed)))),
        (Some("landscapeLeft"), Verified::read_in_a_test())
    );
    assert_eq!(
        ios(Ok(Some(("portrait", Stayed::Never)))),
        (
            Some("portrait"),
            Verified::differs(
                Cause::Device,
                ReadValue::word("portrait"),
                "asked for landscapeLeft and the runner reads the device as portrait after looking \
                 until the 3 s bound"
            )
        )
    );
    assert_eq!(
        ios(Ok(Some(("landscapeLeft", Stayed::Never)))),
        (
            Some("landscapeRight"),
            Verified::differs(
                Cause::Device,
                ReadValue::word("landscapeRight"),
                "asked for landscapeLeft and the runner reads the device as landscapeRight after \
                 looking until the 3 s bound"
            )
        )
    );
    assert_eq!(
        ios(Ok(Some(("unknown", Stayed::Never)))),
        (
            None,
            Verified::unread(
                "the runner reads the device's orientation as unknown after looking until the 3 s bound"
            )
        )
    );
    assert_eq!(
        ios(Err("connection refused")),
        (
            None,
            Verified::unread(
                "the device's orientation could not be read after the turn: connection refused"
            )
        )
    );
    let (now, verified) = ios(Ok(None));
    assert_eq!(now, None);
    assert!(
        verified.read_outcome() == ReadOutcome::Unread
            && verified
                .why()
                .is_some_and(|why| why.contains("no /coordinate-space route")),
        "{verified:?}"
    );
}

#[test]
fn an_orientation_read_and_lost_is_said_with_what_was_read_then_and_now() {
    let lost =
        |said: &str, times| verdict(Orientation::Portrait, read_twice(said, Stayed::Lost(times)));
    assert_eq!(
        lost("landscapeLeft", 1),
        (
            Some("landscapeRight"),
            Verified::differs(
                Cause::Device,
                ReadValue::word("landscapeRight"),
                "the runner read the device as portrait and it did not stay so for 0.5 s on end \
                 (once in the 3 s it was looked for): it now reads the device as landscapeRight"
            )
        )
    );
    assert_eq!(
        lost("faceUp", 2),
        (
            None,
            Verified::unread(
                "the runner read the device as portrait and it did not stay so for 0.5 s on end \
                 (2 times in the 3 s it was looked for): it now reads the device's orientation \
                 as faceUp"
            )
        )
    );
}

#[test]
fn a_simulator_that_may_fold_is_not_verified_by_the_runner_s_turn() {
    let (now, verified) = verdict(Orientation::Portrait, Read::MayFold);
    assert_eq!(now, None);
    assert!(
        verified.read_outcome() == ReadOutcome::Unread
            && verified
                .why()
                .is_some_and(|why| why.contains("cannot tell whether it folds")),
        "{verified:?}"
    );
    assert_eq!(
        verdict(Orientation::Portrait, Read::Devicectl),
        (Some("portrait"), Verified::read_in_a_test())
    );
    assert_eq!(
        verdict(
            Orientation::Portrait,
            Read::DevicectlNot(Unverified::unread("devicectl reads landscapeLeft"))
        ),
        (None, Verified::unread("devicectl reads landscapeLeft"))
    );
}

#[test]
fn an_emulator_s_turn_is_what_its_runner_read_of_the_rotation() {
    assert_eq!(
        verdict(Orientation::LandscapeRight, Read::AndroidRunner(Turn::Read)),
        (Some("landscapeRight"), Verified::read_in_a_test())
    );
    assert_eq!(
        verdict(
            Orientation::LandscapeRight,
            rotated_twice("the display stayed")
        ),
        (
            None,
            Verified::differs(
                Cause::Device,
                ReadValue::of(0.into()),
                "the turn was made and the display's rotation reads otherwise: the display stayed"
            )
        )
    );
}

#[test]
fn every_flow_name_and_the_landscape_alias_parse() {
    assert_eq!(parse_orientation("portrait"), Ok(Orientation::Portrait));
    assert_eq!(
        parse_orientation("landscape"),
        Ok(Orientation::LandscapeLeft)
    );
    assert_eq!(
        parse_orientation("landscapeRight"),
        Ok(Orientation::LandscapeRight)
    );
    assert_eq!(
        parse_orientation("portraitUpsideDown"),
        Ok(Orientation::PortraitUpsideDown)
    );
    assert!(
        parse_orientation("sideways")
            .unwrap_err()
            .contains("portrait |")
    );
}

#[test]
fn a_look_the_runner_never_answered_says_what_to_look_at() {
    use smix_driver::RunnerTransportError as E;
    assert_eq!(facing(Ok(Some("portrait".into()))), Ok("portrait".into()));
    assert_eq!(facing(Ok(None)), Err(None));
    assert_eq!(
        facing(Err(E::NoAnswerWithin {
            endpoint: "/coordinate-space".into(),
            tries: 2,
            each: std::time::Duration::from_millis(20_500),
        })),
        Err(Some(
            "the runner took the /coordinate-space request and did not answer within 41 s \
             (2 tries of 20.5 s); the runner may be waiting on the app under test, for example \
             on a main thread kept busy; look at the screen (`smix sim screenshot --device \
             <device> <out.png>`) and at the app's own log before reading again"
                .into()
        ))
    );
    let refused = E::NonSuccessStatus {
        endpoint: "/coordinate-space".into(),
        status: 500,
        body: "refused".into(),
    };
    let itself = refused.to_string();
    assert_eq!(facing(Err(refused)), Err(Some(itself)));
}

#[test]
fn orientation_read_classification_covers_each_source_and_ending() {
    use ReadOutcome::{Differs, Matched, Unread};
    let ios = read_twice;
    let cases = [
        (Read::Devicectl, Matched),
        (Read::AndroidRunner(Turn::Read), Matched),
        (ios("portrait", Stayed::Stayed), Matched),
        (
            Read::DevicectlNot(turned_otherwise("landscapeLeft".into(), "w".into())),
            Differs,
        ),
        (rotated_twice("w"), Differs),
        (ios("landscapeLeft", Stayed::Lost(1)), Differs),
        (ios("landscapeLeft", Stayed::Never), Differs),
        (read_back_twice("landscapeLeft"), Differs),
        (read_back_twice("faceUp"), Unread),
        (Read::DevicectlNot(Unverified::unread("w")), Unread),
        (Read::MayFold, Unread),
        (Read::IosRunner(Err("w".into())), Unread),
        (Read::IosRunner(Ok(None)), Unread),
        (ios("faceUp", Stayed::Never), Unread),
        (ios("faceUp", Stayed::Lost(1)), Unread),
    ];
    let mut checked = 0;
    for (read, expected) in cases {
        let (_, verified) = verdict(Orientation::Portrait, read);
        assert_eq!(verified.read_outcome(), expected, "{verified:?}");
        checked += 1;
    }
    assert_eq!(checked, 15);
    let (now, verified) = verdict(Orientation::Portrait, ios("faceUp", Stayed::Lost(1)));
    assert_eq!(now, None);
    assert_eq!(
        verified.why(),
        Some(
            "the runner read the device as portrait and it did not stay so for 0.5 s on end \
         (once in the 3 s it was looked for): it now reads the device's orientation as faceUp"
        )
    );
}

#[test]
fn orientation_mismatches_keep_the_observed_values() {
    let got = |read| verdict(Orientation::Portrait, read).1.split().unwrap_err();
    let cases = [
        (
            turned_otherwise("landscapeLeft".into(), "w".into()),
            ReadValue::word("landscapeLeft"),
        ),
        (got(rotated_twice("w")), ReadValue::of(0.into())),
        (
            got(read_twice("landscapeLeft", Stayed::Lost(1))),
            ReadValue::word("landscapeRight"),
        ),
        (
            got(read_twice("landscapeLeft", Stayed::Never)),
            ReadValue::word("landscapeRight"),
        ),
        (
            got(read_back_twice("landscapeLeft")),
            ReadValue::word("landscapeLeft"),
        ),
    ];
    let mut checked = 0;
    for (not, read) in cases {
        assert_eq!(not.read(), Some(&read), "{not:?}");
        assert_eq!(not.whose(), Some(Cause::Device), "{not:?}");
        checked += 1;
    }
    assert_eq!(checked, 5);
}

/// The iOS runner's last two reads of its own turn, the same.
fn read_back_twice(read: &str) -> Read {
    Read::IosRunnerOtherwise {
        read: read.into(),
        previous: Some(read.into()),
    }
}

/// The display at rotation 0 at the Android runner's last two looks.
fn rotated_twice(saw: &str) -> Read {
    rotated(Some(0), Some(0), saw)
}

fn rotated(rotation: Option<i64>, previous: Option<i64>, saw: &str) -> Read {
    Read::AndroidRunner(Turn::ReadOtherwise {
        saw: saw.into(),
        rotation,
        previous,
    })
}

/// A runner that reads its own turn back is held to its last two reads as
/// smix's own looks are: one that says no earlier read is not judged.
#[test]
fn a_runner_s_two_different_reads_of_its_turn_are_still_turning() {
    let not = |read| verdict(Orientation::Portrait, read);
    let ios = |previous: Option<&str>| {
        not(Read::IosRunnerOtherwise {
            read: "landscapeLeft".into(),
            previous: previous.map(str::to_owned),
        })
    };
    let (now, turning) = ios(Some("faceUp"));
    assert_eq!(now, Some("landscapeLeft"));
    assert_eq!(
        turning.last_reads(),
        Some(&["faceUp", "landscapeLeft"].map(ReadValue::word))
    );
    assert_eq!(
        turning.why(),
        Some(
            "asked for portrait and the runner read the device back as faceUp at one look and \
             landscapeLeft at the next after the turn"
        )
    );
    let (_, turning) = not(rotated(Some(0), Some(3), "w"));
    assert_eq!(
        turning.last_reads(),
        Some(&[3, 0].map(|rotation| ReadValue::of(rotation.into())))
    );
    assert_eq!(
        turning.why(),
        Some(
            "the turn was made and the display's rotation read 3 at one look and 0 at the next: w"
        )
    );
    let mut checked = 0;
    for once in [ios(None).1, not(rotated(Some(0), None, "w")).1] {
        assert_eq!(once.read_outcome(), ReadOutcome::Unread, "{once:?}");
        assert_eq!(once.last_reads(), None, "{once:?}");
        assert!(
            once.why()
                .is_some_and(|why| why.contains("no read before the last is known")),
            "{once:?}"
        );
        checked += 1;
    }
    assert_eq!(checked, 2);
    let saw = "no look at the display's rotation finished (asked for 1); \
               com.example.app does not fix the orientation (requested -1)";
    let (_, none) = not(rotated(None, None, saw));
    assert_eq!(
        none.why(),
        Some(format!("the turn was made and the display's rotation was not read: {saw}").as_str())
    );
}

/// Two facings at the last two looks are a device still turning: both are
/// said, in the words a turn is asked in, and neither is the answer.
#[test]
fn two_facings_at_the_last_two_looks_are_still_turning() {
    let mut checked = 0;
    for (how, earlier) in [(Stayed::Never, false), (Stayed::Lost(1), true)] {
        for (older, newer, words) in [
            (
                "landscapeLeft",
                "landscapeRight",
                ["landscapeRight", "landscapeLeft"],
            ),
            ("landscapeLeft", "faceUp", ["landscapeRight", "faceUp"]),
            ("faceUp", "landscapeLeft", ["faceUp", "landscapeRight"]),
        ] {
            let read = Read::IosRunner(Ok(Some(((newer.into(), how), Some(older.into())))));
            let not = verdict(Orientation::Portrait, read).1.split().unwrap_err();
            assert_eq!(
                not.last_reads(),
                Some(&words.map(ReadValue::word)),
                "{not:?}"
            );
            assert_eq!(not.read(), None, "{not:?}");
            let both = format!("{} at one look and {} at the next", words[0], words[1]);
            assert!(not.why().contains(&both), "{not:?}");
            assert_eq!(
                not.why().contains("read as asked at an earlier look, then"),
                earlier,
                "{not:?}"
            );
            checked += 1;
        }
        let once = Read::IosRunner(Ok(Some((("landscapeLeft".into(), how), None))));
        let not = verdict(Orientation::Portrait, once).1.split().unwrap_err();
        assert_eq!((not.whose(), not.last_reads()), (None, None), "{not:?}");
    }
    assert_eq!(checked, 6);
}
