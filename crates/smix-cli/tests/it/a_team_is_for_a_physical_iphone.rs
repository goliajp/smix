//! `runner up --team` signs the runner of a physical iPhone. For any other
//! device nothing is signed, and a team that was typed is refused by name
//! as a usage error, before anything is built, started or stopped: the
//! same refusal `--runner-bundle-prefix` gets, in the same sentence when
//! both were typed.

use super::a_device_change_is_read_back::{Host, done};
use super::a_scope_is_taken_in_turn::text;
use smix_simctl::registry::DeviceKind;

const TEAM: &str = "ZZTEAM0001";
const ADB: &str = "devices*) echo 'List of devices attached'; exit 0;;";
const UNREGISTERED: &str = "00000000-0000-4000-8000-0000000000C9";

/// The `--kind` value, a made-up id of its shape, and how the refusal
/// names the kind of device.
fn a_device_of(kind: DeviceKind) -> Option<(&'static str, &'static str, &'static str)> {
    match kind {
        DeviceKind::PhysicalIos => None,
        DeviceKind::Simulator => Some((
            "simulator",
            "00000000-0000-4000-8000-0000000000C1",
            "a simulator's runner is built unsigned",
        )),
        DeviceKind::Emulator => Some(("emulator", "emulator-5998", "the Android runner is an APK")),
        DeviceKind::PhysicalAndroid => Some((
            "physical-android",
            "MADEUPSERIAL01",
            "the Android runner is an APK",
        )),
    }
}

/// What the host tools were asked beyond listing what is there.
fn acted(host: &Host) -> Vec<String> {
    host.asked()
        .into_iter()
        .chain(host.asked_xcrun())
        .filter(|call| !call.starts_with("devices") && !call.starts_with("simctl list"))
        .collect()
}

fn refused(host: &Host, line: &[&str], parts: &[&str]) {
    let before = acted(host);
    let out = host.run(line);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{line:?}: {said}");
    for part in parts {
        assert!(
            said.contains(part),
            "{part:?} missing from {line:?}: {said}"
        );
    }
    assert_eq!(acted(host), before, "{line:?} acted before it refused");
}

#[test]
fn runner_up_refuses_a_team_for_a_device_whose_runner_is_not_signed() {
    let host = Host::with_adb("team-runner-up-refused", ADB);
    let mut kinds = 0;
    for kind in DeviceKind::ALL {
        let Some((flag, id, why)) = a_device_of(kind) else {
            continue;
        };
        let alias = format!("made-up-{flag}");
        done(
            &host,
            &["sim", "register", &alias, "--device", id, "--kind", flag],
        );
        refused(
            &host,
            &[
                "runner",
                "up",
                "--device",
                &alias,
                "--app",
                "com.example.app",
                "--team",
                TEAM,
            ],
            &[
                &format!("--team {TEAM} applies to a physical iPhone only"),
                why,
                &format!("{alias} is not registered as a physical iPhone"),
                "drop --team",
            ],
        );
        kinds += 1;
    }
    assert_eq!(kinds, 3);

    // an id the registry does not hold is taken for a simulator
    refused(
        &host,
        &["runner", "up", "--device", UNREGISTERED, "--team", TEAM],
        &[
            &format!("--team {TEAM} applies to a physical iPhone only"),
            "a simulator's runner is built unsigned",
            "smix takes an unregistered one for a simulator",
            "--kind physical-ios",
        ],
    );
    // and with `--platform android`, for an Android device
    refused(
        &host,
        &[
            "runner",
            "up",
            "--platform",
            "android",
            "--device",
            "emulator-5996",
            "--team",
            TEAM,
        ],
        &[
            &format!("--team {TEAM} applies to a physical iPhone only"),
            "the Android runner is an APK",
        ],
    );
}

#[test]
fn a_team_and_a_prefix_typed_together_are_refused_in_one_sentence() {
    let host = Host::with_adb("team-and-prefix-refused", ADB);
    refused(
        &host,
        &[
            "runner",
            "up",
            "--device",
            UNREGISTERED,
            "--team",
            TEAM,
            "--runner-bundle-prefix",
            "com.example.team",
        ],
        &[
            &format!(
                "--team {TEAM} and --runner-bundle-prefix com.example.team apply to a \
                 physical iPhone only"
            ),
            "drop --team and --runner-bundle-prefix",
        ],
    );
    // the prefix alone is the same refusal with the same exit code
    refused(
        &host,
        &[
            "runner",
            "up",
            "--device",
            UNREGISTERED,
            "--runner-bundle-prefix",
            "com.example.team",
        ],
        &[
            "--runner-bundle-prefix com.example.team applies to a physical iPhone only",
            "drop --runner-bundle-prefix",
        ],
    );
}
