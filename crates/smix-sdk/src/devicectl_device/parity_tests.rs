use super::*;
use crate::device_control::{ACTION_LEVELS, ActionLevel};

/// Which methods this impl carries out for real.
///
/// Listed here rather than derived so that adding one is a deliberate
/// edit — the kind that makes someone check `devicectl --help` first.
/// A method on this list is NOT called by the test below: calling an
/// implemented method dials the device, and the first time this list
/// was one entry short the unit suite took a screenshot of a phone
/// that happened to be plugged in.
const IMPLEMENTED: &[&str] = &[
    "screenshot",
    "start_recording",
    "stop_recording",
    "pasteboard_set",
    "pasteboard_get",
    "location_set",
    "location_start",
    "location_clear",
    "launch",
    "launch_with_args",
    "install",
    "uninstall",
    "open_url",
    // Metadata, not an action on the device.
    "platform",
    "as_ios_simctl",
    "is_physical",
    "authorization_device",
    "allows",
    "recording_pid",
    // answered by the trait's default: a phone's launch cannot be
    // told apart from a finished one
    "take_launch_note",
];

#[test]
fn what_this_backend_carries_out_is_what_the_table_says_works_on_a_phone() {
    // Both directions, because each alone has a quiet way to be
    // wrong. A method implemented here while the table still refuses
    // it is a capability nobody is told about — that was the state of
    // `screenshot` for an afternoon in v10.2, with every test green.
    // A cell that says Works with nothing behind it is the older and
    // worse failure.
    use crate::device_control::{ACTION_PLATFORMS, Availability};
    use smix_simctl::registry::DeviceKind;
    let idx = DeviceKind::ALL
        .iter()
        .position(|k| *k == DeviceKind::PhysicalIos)
        .expect("PhysicalIos is a kind");
    let works: Vec<&str> = ACTION_PLATFORMS
        .iter()
        .filter(|(_, row)| matches!(row[idx], Availability::Works))
        .map(|(name, _)| *name)
        .collect();
    let unannounced: Vec<&&str> = IMPLEMENTED.iter().filter(|n| !works.contains(n)).collect();
    let unbacked: Vec<&&str> = works.iter().filter(|n| !IMPLEMENTED.contains(n)).collect();
    assert!(
        unannounced.is_empty() && unbacked.is_empty(),
        "implemented here but refused in the table: {unannounced:?}; \
             Works in the table with nothing here: {unbacked:?}"
    );
}

#[tokio::test]
async fn every_classified_action_is_either_done_or_refused() {
    // The third constraint of §9#1, made checkable: there is no
    // third state. A method that is neither implemented nor refusing
    // is one that returns a success it did not earn, and that is the
    // exact failure this whole implementation exists to avoid.
    //
    // Read from ACTION_LEVELS rather than a second hand-written
    // list, so a new trait method cannot slip past by being absent
    // from a table nobody updated.
    let c = DevicectlClient::new("00000000-0000000000000000");
    let udid = c.udid().to_string();
    let mut unaccounted = Vec::new();

    for (name, level) in ACTION_LEVELS {
        if IMPLEMENTED.contains(name) {
            continue;
        }
        // Observe-level metadata needs no refusal.
        if *level == ActionLevel::Observe && !is_device_read(name) {
            continue;
        }
        let refusal = match *name {
            "terminate" => err_of(c.terminate(&udid, "b").await),
            "keychain_reset" => err_of(c.keychain_reset(&udid).await),
            "privacy_reset_all" => err_of(c.privacy_reset_all(&udid, "b").await),
            "clear_app_sandbox" => err_of(c.clear_app_sandbox(&udid, "b").await),
            "user_defaults_delete" => err_of(c.user_defaults_delete(&udid, "b", "k").await),
            "send_push" => err_of(c.send_push(&udid, "b", "p").await),
            "set_permission" => err_of(
                c.set_permission(&udid, "b", Permission::Camera, PermissionAction::Grant)
                    .await,
            ),
            "add_media" => err_of(c.add_media(&udid, &[]).await),
            "start_recording" => err_of(
                c.start_recording(&udid, std::path::Path::new("/tmp/x"))
                    .await,
            ),
            "stop_recording" => err_of(c.stop_recording().await),
            "screenshot" => err_of(c.screenshot(&udid).await.map(|_| ())),
            "capture_bgra" => err_of(c.capture_bgra(&udid).await.map(|_| ())),
            "set_animations_quiet" => err_of(c.set_animations_quiet(&udid, true).await),
            "reverse_port" => err_of(c.reverse_port(&udid, 8080, 8080).await),
            "reverse_port_remove" => err_of(c.reverse_port_remove(&udid, 8080).await),
            "wake" => err_of(c.wake(&udid).await),
            "set_stay_awake" => err_of(c.set_stay_awake(&udid, true).await),
            "lay_for_orientation" => err_of(
                c.lay_for_orientation(&udid, smix_driver::Orientation::Portrait)
                    .await,
            ),
            "frontmost_app" => err_of(c.frontmost_app(&udid).await.map(|_| ())),
            "crash_reports" => err_of(c.crash_reports(&udid).await.map(|_| ())),
            other => Some(format!("UNCHECKED: no case for {other}")),
        };
        match refusal {
            Some(msg) if msg.contains("physical device") => {}
            Some(msg) => unaccounted.push(format!("{name}: {msg}")),
            None => unaccounted.push(format!("{name}: returned Ok — a success it did not earn")),
        }
    }

    assert!(
        unaccounted.is_empty(),
        "methods neither implemented nor refused:\n  {}",
        unaccounted.join("\n  ")
    );
}

/// Does this observe-level method actually read the device?
///
/// `platform` and `as_ios_simctl` describe the binding; the rest go
/// to hardware and so must answer for themselves.
fn is_device_read(name: &str) -> bool {
    matches!(
        name,
        "screenshot"
                | "capture_bgra"
                | "pasteboard_get"
                // Reads of the device rather than of the binding: each
                // one asks the hardware a question, so each one owes an
                // answer or a refusal.
                | "frontmost_app"
                | "crash_reports"
    )
}

fn err_of<T>(r: Result<T, DeviceControlError>) -> Option<String> {
    r.err().map(|e| e.to_string())
}
