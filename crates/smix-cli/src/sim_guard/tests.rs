use super::*;
use crate::SimAction;
use crate::permission_cmd;
use smix_simctl::registry::DeviceKind;

// Turning a device on and off was an Apple-only idea here, and an
// Android emulator therefore had no way to be started *by smix* —
// so no way to be recorded as started. Every ownership question
// above this rests on the one fact nobody could write down: who
// turned this device on. Measured cost over one day: another person
// driving smix on this machine took a release's emulator out from
// under it a dozen times, and two release gates picked their device
// instead of ours. Neither side could tell, because neither side
// could ask.

/// The kinds of device a verb works on; `None` for one that acts on none.
pub(super) fn works_on(action: &SimAction) -> Option<Vec<DeviceKind>> {
    let row = row_of(action);
    (row != Row::NoDevice).then(|| {
        DeviceKind::ALL
            .iter()
            .copied()
            .filter(|kind| row.cell(*kind) == Some(Availability::Works))
            .collect()
    })
}

fn kinds(action: &SimAction) -> Vec<DeviceKind> {
    works_on(action).expect("this verb acts on a device")
}

fn boot() -> SimAction {
    SimAction::Boot {
        device: String::new(),
        cold: false,
        window: false,
        wait_ms: 0,
        unlock_pin: None,
    }
}

fn shutdown() -> SimAction {
    SimAction::Shutdown {
        device: String::new(),
    }
}

#[test]
fn booting_and_stopping_reach_emulators() {
    for action in [boot(), shutdown()] {
        let k = kinds(&action);
        assert!(
            k.contains(&DeviceKind::Emulator),
            "an emulator cannot be powered by smix, so nothing can record who did: {k:?}"
        );
        assert!(
            k.contains(&DeviceKind::Simulator),
            "the iOS path must survive the widening: {k:?}"
        );
    }
}

/// The half that goes quietly wrong if only the first is written.
/// Widening a set is one edit from widening it too far, and a phone
/// powered off by a release gate is not recovered by re-running the
/// gate.
#[test]
fn no_physical_device_is_powered_here() {
    for action in [boot(), shutdown()] {
        let k = kinds(&action);
        for forbidden in [DeviceKind::PhysicalIos, DeviceKind::PhysicalAndroid] {
            assert!(
                !k.contains(&forbidden),
                "this path claims to reach {forbidden:?} — section 9 #1 does not put \
                 a physical device's power state on it"
            );
        }
    }
}

/// A device you can register and drive, you can also load.
///
/// v4.0 made a physical Android device registrable, addressable and
/// drivable, and left it impossible to put an app on: `Install`
/// routed to simctl alone, while `smix-adb` had carried the call
/// that does it the whole time. The device guard refuses the bare
/// form and names smix as the way through, so the two pointed at
/// each other — and a consumer moved all eight copies of that guard
/// aside to get a build onto a phone.
///
/// Shape only: `works_on` reads nothing but its argument. A
/// test that consulted the registry would pass or fail on whatever
/// this machine happens to have registered, which is how the
/// classification test went red the day device records moved.
#[test]
fn payload_verbs_reach_android() {
    use smix_simctl::registry::DeviceKind::{Emulator, PhysicalAndroid, PhysicalIos, Simulator};
    let install = works_on(&SimAction::Install {
        device: String::new(),
        app_path: std::path::PathBuf::new(),
    })
    .expect("install takes a device");
    assert!(install.contains(&Emulator), "install: {install:?}");
    assert!(install.contains(&PhysicalAndroid), "install: {install:?}");
    assert!(install.contains(&Simulator), "install: {install:?}");
    // A registered iPhone too, since `DevicectlClient::install` was
    // wired: the CLI refused it for a while afterwards because it
    // kept its own list of where each verb worked, and that list
    // still said what had been true before.
    assert!(
        install.contains(&PhysicalIos),
        "install refuses a registered iPhone and devicectl installs on one: {install:?}"
    );

    let uninstall = works_on(&SimAction::Uninstall {
        device: String::new(),
        app: String::new(),
    })
    .expect("uninstall takes a device");
    for kind in [Simulator, PhysicalIos, Emulator, PhysicalAndroid] {
        assert!(
            uninstall.contains(&kind),
            "uninstall dropped {kind:?}: {uninstall:?}"
        );
    }
}

/// The five verbs that arrange or read a handset, and the kinds of
/// device each one reaches.
///
/// Shape only, for the same reason as the test above: this reads
/// nothing but its argument.
#[test]
fn arranging_verbs_reach_the_kinds_that_have_a_path() {
    use smix_simctl::registry::DeviceKind;
    use smix_simctl::registry::DeviceKind::{Emulator, PhysicalAndroid, PhysicalIos, Simulator};

    let android_only: Vec<(&str, Option<Vec<DeviceKind>>)> = vec![
        (
            "wake",
            works_on(&SimAction::Wake {
                device: String::new(),
            }),
        ),
        (
            "stay-awake",
            works_on(&SimAction::StayAwake {
                device: String::new(),
                state: true,
            }),
        ),
        (
            "frontmost",
            works_on(&SimAction::Frontmost {
                device: String::new(),
                json: false,
            }),
        ),
    ];
    for (name, kinds) in android_only {
        let kinds = kinds.unwrap_or_else(|| panic!("{name} takes a device"));
        assert!(kinds.contains(&Emulator), "{name}: {kinds:?}");
        assert!(kinds.contains(&PhysicalAndroid), "{name}: {kinds:?}");
        // Neither simctl nor devicectl has a verb for any of these,
        // and claiming one would attempt a capability that is not
        // there instead of saying so (§9 #1 ③).
        assert!(
            !kinds.contains(&Simulator),
            "{name} claims a simulator: {kinds:?}"
        );
        assert!(
            !kinds.contains(&PhysicalIos),
            "{name} claims a physical iPhone: {kinds:?}"
        );
    }

    // A simulator's crash reports are on this machine and name it; a
    // phone's stay on the phone.
    let crashes = works_on(&SimAction::Crashes {
        device: String::new(),
        app: None,
        json: false,
    })
    .expect("crashes takes a device");
    for kind in [Emulator, PhysicalAndroid, Simulator] {
        assert!(crashes.contains(&kind), "crashes on {kind:?}: {crashes:?}");
    }
    assert!(
        !crashes.contains(&PhysicalIos),
        "crashes on a phone: {crashes:?}"
    );

    // The odd one out: a simulator answers this through
    // `simctl privacy`, and only a physical iPhone refuses.
    let permission = works_on(&SimAction::Permission(permission_cmd::PermissionArgs {
        device: String::new(),
        app: String::new(),
        permission: String::new(),
        action: Some(smix_sdk::PermissionAction::Grant),
    }))
    .expect("permission takes a device");
    for kind in [Simulator, Emulator, PhysicalAndroid] {
        assert!(permission.contains(&kind), "permission dropped {kind:?}");
    }
    assert!(
        !permission.contains(&PhysicalIos),
        "a device's TCC grants are its owner's: {permission:?}"
    );
}

/// Each of the five points at the row of the platform table that
/// carries its refusal.
///
/// Without this they fall to the generic sentence, which says the
/// command runs through simctl — false for all five, and the kind of
/// true-looking wrong answer a caller acts on.
#[test]
fn arranging_verbs_take_their_refusal_from_the_table() {
    use smix_sdk::device_control::availability;
    use smix_simctl::registry::DeviceKind::Simulator;

    let pairs = [
        (
            row_of(&SimAction::Wake {
                device: String::new(),
            }),
            "wake",
        ),
        (
            row_of(&SimAction::StayAwake {
                device: String::new(),
                state: false,
            }),
            "set_stay_awake",
        ),
        (
            row_of(&SimAction::Permission(permission_cmd::PermissionArgs {
                device: String::new(),
                app: String::new(),
                permission: String::new(),
                action: Some(smix_sdk::PermissionAction::Grant),
            })),
            "set_permission",
        ),
        (
            row_of(&SimAction::Frontmost {
                device: String::new(),
                json: false,
            }),
            "frontmost_app",
        ),
        (
            row_of(&SimAction::Crashes {
                device: String::new(),
                app: None,
                json: false,
            }),
            "crash_reports",
        ),
    ];
    for (mapped, expected) in pairs {
        assert_eq!(
            mapped,
            Row::Action(expected),
            "verb does not name its table row"
        );
        // And the row is real: a name the table has never heard of
        // would map cleanly here and produce nothing to print.
        assert!(
            availability(expected, Simulator).is_some(),
            "{expected} is not a row in the platform table"
        );
    }
}

fn log() -> SimAction {
    SimAction::Log(crate::sim_log::LogArgs {
        device: String::new(),
        app: None,
        since: None,
        grep: None,
        level: None,
        follow: false,
        timeout_ms: None,
    })
}

/// A simulator's log is refused by the guard, like any other verb's row.
#[test]
fn a_log_is_judged_by_its_row() {
    assert_eq!(row_of(&log()), Row::Command("app_log"));
    assert!(refusal_for(&log(), "MADE-UP-SIM", DeviceKind::Simulator).is_some());
    assert!(
        destroys(&log()).is_none(),
        "reading a log takes nothing away"
    );
}
