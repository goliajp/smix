use super::*;
use crate::outcome::held::{devices, held};
use crate::outcome::looked::Stayed;
use smix_driver::Turn;
use smix_error::Cause;
use smix_runner_wire::{ReadOutcome, ReadValue};

/// Everything a turn can be followed by; `route` is what
/// `/coordinate-space` would name the orientation asked for.
fn reads(route: &str) -> Vec<(Read, bool)> {
    let said = |s: &str, how| Read::IosRunner(Ok(Some((s.to_owned(), how))));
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
        (Read::AndroidRunner(Turn::Read), true),
        (
            Read::AndroidRunner(Turn::ReadOtherwise("the display stayed".into())),
            false,
        ),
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
            | Read::AndroidRunner(Turn::Read | Turn::ReadOtherwise(_)) => {}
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
                    let (now, verified) = verdict(asked, read);
                    turned(device, now, verified, None)
                });
                built += 1;
                as_asked += usize::from(yes);
            }
        }
    }
    assert_eq!(asked_for, 4);
    assert_eq!(built, 4 * 4 * 16);
    assert_eq!(as_asked, 4 * 4 * 3);
}

#[test]
fn a_turn_is_verified_only_by_a_read_that_agrees() {
    let asked = Orientation::LandscapeLeft;
    let ios = |read: Result<Option<(&str, Stayed)>, &str>| {
        verdict(
            asked,
            Read::IosRunner(
                read.map(|s| s.map(|(s, how)| (s.to_owned(), how)))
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
                 for 3 s"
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
                 looking for 3 s"
            )
        )
    );
    assert_eq!(
        ios(Ok(Some(("unknown", Stayed::Never)))),
        (
            None,
            Verified::unread(
                "the runner reads the device's orientation as unknown after looking for 3 s"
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
    let lost = |said: &str, times| {
        verdict(
            Orientation::Portrait,
            Read::IosRunner(Ok(Some((said.to_owned(), Stayed::Lost(times))))),
        )
    };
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
            Read::AndroidRunner(Turn::ReadOtherwise("the display stayed".into()))
        ),
        (
            None,
            Verified::differs(
                Cause::Device,
                ReadValue::flag(false),
                "the turn was made and the display's rotation reads otherwise: the display stayed"
            )
        )
    );
}

#[test]
fn every_orientation_a_turn_asks_for_is_read_from_the_route_s_name() {
    let mut read = 0;
    for (said, o) in [
        ("portrait", Orientation::Portrait),
        ("portraitUpsideDown", Orientation::PortraitUpsideDown),
        ("landscapeRight", Orientation::LandscapeLeft),
        ("landscapeLeft", Orientation::LandscapeRight),
    ] {
        assert_eq!(turned_to(said), Some(o), "{said}");
        read += 1;
    }
    assert_eq!(read, 4);
    for said in ["faceUp", "faceDown", "unknown", ""] {
        assert_eq!(turned_to(said), None, "{said}");
    }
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
    let ios = |word: &str, stayed| Read::IosRunner(Ok(Some((word.into(), stayed))));
    let cases = [
        (Read::Devicectl, Matched),
        (Read::AndroidRunner(Turn::Read), Matched),
        (ios("portrait", Stayed::Stayed), Matched),
        (
            Read::DevicectlNot(turned_otherwise("landscapeLeft".into(), "w".into())),
            Differs,
        ),
        (
            Read::AndroidRunner(Turn::ReadOtherwise("w".into())),
            Differs,
        ),
        (ios("landscapeLeft", Stayed::Lost(1)), Differs),
        (ios("landscapeLeft", Stayed::Never), Differs),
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
    assert_eq!(checked, 13);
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
        (
            got(Read::AndroidRunner(Turn::ReadOtherwise("w".into()))),
            ReadValue::flag(false),
        ),
        (
            got(Read::IosRunner(Ok(Some((
                "landscapeLeft".into(),
                Stayed::Lost(1),
            ))))),
            ReadValue::word("landscapeRight"),
        ),
        (
            got(Read::IosRunner(Ok(Some((
                "landscapeLeft".into(),
                Stayed::Never,
            ))))),
            ReadValue::word("landscapeRight"),
        ),
    ];
    let mut checked = 0;
    for (not, read) in cases {
        assert_eq!(not.read(), Some(&read), "{not:?}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}

const ASKED: [Orientation; 4] = [
    Orientation::Portrait,
    Orientation::PortraitUpsideDown,
    Orientation::LandscapeLeft,
    Orientation::LandscapeRight,
];

fn frame(w: f64, h: f64) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
    }
}

/// A tall frame has turned for a portrait and not for a landscape, a wide
/// one the other way about, and a square one cannot tell.
#[test]
fn the_app_turned_when_its_frame_lies_the_way_asked() {
    let mut told = 0;
    for asked in ASKED {
        let landscape = match asked {
            Orientation::LandscapeLeft | Orientation::LandscapeRight => true,
            Orientation::Portrait | Orientation::PortraitUpsideDown => false,
        };
        assert_eq!(app_turned(asked, frame(874.0, 402.0)), Some(landscape));
        assert_eq!(app_turned(asked, frame(402.0, 874.0)), Some(!landscape));
        assert_eq!(app_turned(asked, frame(500.0, 500.0)), None);
        told += 1;
    }
    assert_eq!(told, 4);
}

/// The turn on an iPhone says where it read, the frame and whether the app
/// turned; a frame not read is `null` in both, and a path that reads no
/// frame leaves them out.
#[test]
fn a_turn_says_the_app_s_frame_beside_the_runner_s_value() {
    let device = || crate::outcome::Device {
        id: "5A5A5A5A-0000-4000-8000-0000000051A1".into(),
        kind: smix_simctl::registry::DeviceKind::Simulator,
    };
    let after = |app| {
        let outcome = turned(
            device(),
            Some("landscapeLeft"),
            Verified::read_in_a_test(),
            app,
        );
        serde_json::to_value(&outcome).expect("a result serializes")["after"].clone()
    };
    let asked = Orientation::LandscapeLeft;
    assert_eq!(
        after(Some((asked, Some(frame(402.0, 874.0))))),
        serde_json::json!({
            "orientation": "landscapeLeft",
            "read": "runner-set-value",
            "appFrame": { "x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0 },
            "appTurned": false,
        })
    );
    assert_eq!(
        after(Some((asked, Some(frame(874.0, 402.0)))))["appTurned"],
        true
    );
    assert_eq!(
        after(Some((asked, None))),
        serde_json::json!({
            "orientation": "landscapeLeft",
            "read": "runner-set-value",
            "appFrame": null,
            "appTurned": null,
        })
    );
    assert_eq!(
        after(None),
        serde_json::json!({ "orientation": "landscapeLeft", "read": "runner-set-value" })
    );
}
