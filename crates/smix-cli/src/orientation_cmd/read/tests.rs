use super::super::tests::reads;
use super::*;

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
        let from = ReadFrom::RunnerSetValue;
        let outcome = turned(
            device(),
            Some("landscapeLeft"),
            Verified::read_in_a_test(),
            from,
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

/// A result says `devicectl-display` where devicectl read a foldable's lit
/// screen and `runner-set-value` wherever else the read was made, each a
/// word of the command's row in the table of changes.
#[test]
fn a_turn_says_which_reader_its_result_stands_on() {
    let row = crate::outcome::changes::SIM_ORIENTATION.from();
    let mut said = std::collections::BTreeSet::new();
    for (read, _) in reads("portrait") {
        let from = read_from(&read);
        let want = match read {
            Read::Devicectl | Read::DevicectlNot(_) => ReadFrom::DevicectlDisplay,
            Read::MayFold
            | Read::IosRunner(_)
            | Read::IosRunnerOtherwise { .. }
            | Read::AndroidRunner(_) => ReadFrom::RunnerSetValue,
        };
        assert_eq!(from, want, "{read:?}");
        assert!(
            row.contains(&from),
            "{read:?} says {from:?}, not in {row:?}"
        );
        said.insert(from.word());
    }
    let row: std::collections::BTreeSet<&str> = row.iter().map(|f| f.word()).collect();
    assert_eq!(said, row);
    assert_eq!(said.len(), 2);
    let device = crate::outcome::Device {
        id: "5A5A5A5A-0000-4000-8000-0000000051A1".into(),
        kind: smix_simctl::registry::DeviceKind::Simulator,
    };
    let (now, verified) = verdict(Orientation::Portrait, Read::Devicectl);
    let outcome = turned(device, now, verified, read_from(&Read::Devicectl), None);
    let said = serde_json::to_value(&outcome).expect("a result serializes");
    assert_eq!(
        said["after"],
        serde_json::json!({ "orientation": "portrait", "read": "devicectl-display" })
    );
}

#[test]
fn a_device_turned_otherwise_fails_the_turn() {
    let not = turned_otherwise("portrait".into(), "reads portrait".into());
    let result = crate::outcome::changes::SIM_ORIENTATION.done(
        None,
        not.into(),
        crate::outcome::read_from::ReadFrom::RunnerSetValue,
    );
    crate::outcome::held::result_fails_on_what_it_read(result, "sim orientation");
}
