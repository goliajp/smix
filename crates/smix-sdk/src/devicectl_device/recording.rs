//! The checks around starting and ending a recording on a device.

use std::path::Path;

use smix_simctl::DeviceControlError;

use super::*;

/// May a recording be started on this device? Asked before the child is
/// spawned, because a spawned child that dies at once still looks like a
/// started recording to whoever spawned it.
pub(super) fn recording_is_offered(
    list_devices_json: &str,
    udid: &str,
) -> Result<(), DeviceControlError> {
    if device_offers(list_devices_json, udid, CAPABILITY_SCREEN_RECORDING)? {
        return Ok(());
    }
    Err(DeviceControlError::non_zero_exit(
        "start_recording",
        -1,
        format!(
            "{udid} does not offer the Screen Recording capability \
             ({CAPABILITY_SCREEN_RECORDING}), so devicectl would refuse to record it. \
             Which devices offer it is theirs to say — `xcrun devicectl list devices \
             --json-output -` lists each device's capabilities."
        )
        .as_str(),
    ))
}

/// Is this the line `screen-record` prints once it is taking frames?
///
/// `start_recording` returns on this and not on the spawn. Measured
/// 2026-09-19: the line comes 0.6 s after the spawn on a quiet machine and
/// seconds later on a busy one, and a recording interrupted before it
/// exits 3 having written nothing and said nothing — a three-second
/// recording on a loaded machine was simply lost.
pub(super) fn says_recording_started(line: &str) -> bool {
    line.trim() == "Recording started."
}

/// How long `screen-record` gets to say it has started. It connects to
/// the device first; on a machine at load 50 that took a few seconds.
pub(super) const RECORDING_START_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Is this a path `screen-record` will take? It accepts `.mp4` and
/// nothing else, and says so with a usage error after the fact — so the
/// question is asked here, before a child exists to fail.
pub(super) fn recording_destination(path: &Path) -> Result<(), DeviceControlError> {
    let is_mp4 = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
    if is_mp4 {
        return Ok(());
    }
    Err(DeviceControlError::non_zero_exit(
        "start_recording",
        -1,
        format!(
            "`devicectl device capture screen-record` writes .mp4 and nothing else; \
             {} would be refused with a usage error",
            path.display()
        )
        .as_str(),
    ))
}

/// May a recording start? One at a time: a second `screen-record` on the
/// same device would fight the first for the encoder.
pub(super) fn may_begin_recording(in_progress: bool) -> Result<(), DeviceControlError> {
    if in_progress {
        return Err(DeviceControlError::non_zero_exit(
            "start_recording",
            -1,
            "a recording is already in progress (call stop_recording first)",
        ));
    }
    Ok(())
}

/// The recording `stop_recording` is about to end, or the reason there is
/// none.
pub(super) fn recording_to_end<T>(slot: Option<T>) -> Result<T, DeviceControlError> {
    slot.ok_or_else(|| {
        DeviceControlError::non_zero_exit(
            "stop_recording",
            -1,
            "no recording in progress (call start_recording first)",
        )
    })
}
