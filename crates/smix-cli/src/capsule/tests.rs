use super::*;

#[test]
fn state_path_under_workspace() {
    let p = state_path(Path::new("/tmp/ws"), "ABCD-1234");
    assert_eq!(
        p,
        PathBuf::from("/tmp/ws/.smix/capsule/ABCD-1234.state.json")
    );
}

#[test]
fn mode_default_hard_when_simulator_absent() {
    assert_eq!(
        decide_mode(None, false, false).unwrap().0,
        CapsuleMode::Hard
    );
    assert_eq!(decide_mode(None, true, false).unwrap().0, CapsuleMode::Hard);
}

#[test]
fn mode_requires_soft_flag_when_simulator_present() {
    let err = decide_mode(Some("Device Hub is showing this simulator"), false, true).unwrap_err();
    // The reason leads, and both generations are named in the way out:
    // Simulator.app on Xcode <= 26, Device Hub on Xcode 27.
    assert!(
        err.hint.starts_with("Device Hub is showing this simulator"),
        "{:?}",
        err.hint
    );
    assert!(
        err.hint.contains("Simulator.app (Xcode <= 26)") && err.hint.contains("Device Hub"),
        "guard hint should name both generations of the simulator UI, got {:?}",
        err.hint
    );
    assert!(
        err.hint.contains("--soft"),
        "guard hint should suggest --soft, got {:?}",
        err.hint
    );
    // `pkill -INT Simulator` kills nothing on Xcode 27; a command that
    // works on one generation is not advice.
    assert!(
        !err.hint.contains("pkill"),
        "guard hint must not prescribe a kill command, got {:?}",
        err.hint
    );
}

// Device Hub shows only the simulator selected in it, and shows that
// one again when it boots (measured 2026-09-29): running, or having a
// window, is not a reason; showing this UDID is, and so is not being
// able to read which one it shows.
#[test]
fn device_hub_counts_only_when_it_shows_this_simulator() {
    use crate::device_hub::HubShows;
    assert_eq!(on_screen_reason(false, &HubShows::NotRunning), None);
    assert_eq!(on_screen_reason(false, &HubShows::NoWindowOnScreen), None);
    assert_eq!(on_screen_reason(false, &HubShows::Other), None);
    assert!(on_screen_reason(false, &HubShows::This).is_some());
    let unread = on_screen_reason(false, &HubShows::CannotTell("no permission".into()));
    assert!(
        unread
            .as_deref()
            .is_some_and(|r| r.starts_with("no permission")),
        "{unread:?}"
    );
}

#[test]
fn simulator_app_is_a_reason_whatever_device_hub_says() {
    use crate::device_hub::HubShows;
    assert!(on_screen_reason(true, &HubShows::NotRunning).is_some());
    assert!(on_screen_reason(true, &HubShows::Other).is_some());
}

#[test]
fn a_reason_without_require_hard_degrades_and_says_why() {
    let (mode, warning) = decide_mode(Some("cannot tell"), false, false).unwrap();
    assert_eq!(mode, CapsuleMode::Soft);
    assert!(warning.is_some_and(|w| w.starts_with("cannot tell")));
}

#[test]
fn mode_soft_when_explicit() {
    assert_eq!(
        decide_mode(Some("x"), true, false).unwrap().0,
        CapsuleMode::Soft
    );
}

#[test]
fn state_round_trips_json() {
    let s = CapsuleState {
        mode: CapsuleMode::Hard,
        udid: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE".to_string(),
        started_at: "2026-06-14T12:34:56+09:00".to_string(),
        runner_port: 22087,
        capture_endpoint: "http://127.0.0.1:8787".to_string(),
        window_was_on_screen: false,
        no_capture: false,
    };
    let j = serde_json::to_string(&s).unwrap();
    let r: CapsuleState = serde_json::from_str(&j).unwrap();
    assert_eq!(r.mode, CapsuleMode::Hard);
    assert_eq!(r.udid, s.udid);
    assert_eq!(r.started_at, s.started_at);
    assert_eq!(r.runner_port, 22087);
    assert_eq!(r.capture_endpoint, s.capture_endpoint);
    assert!(!r.window_was_on_screen);
    assert!(!r.no_capture);
}

// `capsule down` reads the file `capsule up` wrote, and the `up` may
// have been an older binary: the field's old name must still load.
#[test]
fn state_written_under_the_old_field_name_still_loads() {
    let legacy = r#"{
        "mode": "soft",
        "udid": "X",
        "started_at": "2026-06-14T12:34:56+09:00",
        "runner_port": 22087,
        "capture_endpoint": "http://127.0.0.1:8787",
        "simulator_app_was_running": true
    }"#;
    let r: CapsuleState = serde_json::from_str(legacy).unwrap();
    assert!(r.window_was_on_screen);
}

// State round-trip honors --no-capture flag for scenario recording
// (avoids simctl io recordVideo EBUSY 16 mutex with the live HLS
// capture pipeline).
#[test]
fn state_round_trips_with_no_capture_flag() {
    let s = CapsuleState {
        mode: CapsuleMode::Hard,
        udid: "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE".to_string(),
        started_at: "2026-06-16T12:34:56+09:00".to_string(),
        runner_port: 22087,
        capture_endpoint: "http://127.0.0.1:8787".to_string(),
        window_was_on_screen: false,
        no_capture: true,
    };
    let j = serde_json::to_string(&s).unwrap();
    let r: CapsuleState = serde_json::from_str(&j).unwrap();
    assert!(r.no_capture);
}

// state.json written by older binaries (without the `no_capture`
// field) deserializes with no_capture=false default. Forward compat.
#[test]
fn state_back_compat_missing_no_capture_field_defaults_false() {
    let legacy = r#"{
        "mode": "hard",
        "udid": "X",
        "started_at": "2026-06-14T12:34:56+09:00",
        "runner_port": 22087,
        "capture_endpoint": "http://127.0.0.1:8787",
        "simulator_app_was_running": false
    }"#;
    let r: CapsuleState = serde_json::from_str(legacy).unwrap();
    assert!(!r.no_capture);
}

/// Only a simulator gets a capsule. Anything else is refused with the
/// device named and the command that does bring it up, before simctl is
/// asked to boot something it has never heard of.
#[test]
fn capsule_is_refused_for_anything_but_a_simulator() {
    use smix_simctl::registry::DeviceKind;
    assert_eq!(
        capsule_supports(
            DeviceKind::Simulator,
            "E428EBF9-A246-4D68-A368-E561DB6B4079"
        ),
        Ok(())
    );
    for (kind, device, instead) in [
        (DeviceKind::Emulator, "emulator-5998", "--platform android"),
        (
            DeviceKind::PhysicalAndroid,
            "R5XXXXXXXXX",
            "--platform android",
        ),
        (
            DeviceKind::PhysicalIos,
            "00008110-000A1B2C3D4E5F60",
            "--app <BUNDLE-ID>",
        ),
    ] {
        let why = capsule_supports(kind, device).expect_err("only a simulator takes a capsule");
        assert!(why.contains(device), "the refusal names the device: {why}");
        assert!(
            why.contains(&format!("smix runner up --device {device} {instead}")),
            "the refusal names the command that brings it up: {why}"
        );
    }
}
