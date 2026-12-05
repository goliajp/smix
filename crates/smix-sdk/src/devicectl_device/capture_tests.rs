
use super::*;

const UDID: &str = "00000000-0000000000000000";

// Recorded from `xcrun devicectl device capture screenshot` against a
// booted simulator on 2026-09-19 (Xcode 27, JSON version 5). The
// phone's answer has the same shape; devicectl does not distinguish.
const SCREENSHOT_JSON: &str = include_str!("../../tests/fixtures/devicectl/screenshot.sim.json");

#[test]
fn screenshot_argv_names_the_device_the_file_and_the_json() {
    let c = DevicectlClient::new(UDID);
    let v = c.argv(DevicectlVerb::Screenshot {
        destination: "/tmp/a.png",
        json_output: "/tmp/a.json",
    });
    assert_eq!(
        v,
        [
            "device",
            "capture",
            "screenshot",
            "--device",
            UDID,
            "--destination",
            "/tmp/a.png",
            "--json-output",
            "/tmp/a.json",
        ]
    );
}

#[test]
fn a_recorded_screenshot_result_is_read_from_result_not_the_deprecated_dicts() {
    let r = parse_screenshot_result(SCREENSHOT_JSON).expect("the recorded answer parses");
    assert_eq!((r.width, r.height), (1206, 2622));
    assert_eq!(r.image_format, "png");
    assert!(r.destination.starts_with("file://"), "{}", r.destination);
}

#[test]
fn a_recording_runs_until_it_is_told_to_stop() {
    // No `--duration`: the trait's pair is start…stop, so the caller
    // decides how long. A duration chosen at the start would hand
    // that decision to the moment that knows least.
    let c = DevicectlClient::new(UDID);
    let v = c.argv(DevicectlVerb::ScreenRecord {
        destination: "/tmp/a.mov",
    });
    assert_eq!(
        v,
        [
            "device",
            "capture",
            "screen-record",
            "--device",
            UDID,
            "--destination",
            "/tmp/a.mov",
        ]
    );
}

#[test]
fn a_second_start_is_refused_and_a_stop_with_nothing_running_is_too() {
    assert!(may_begin_recording(false).is_ok());
    let again = may_begin_recording(true).expect_err("one recording at a time");
    assert!(again.to_string().contains("already in progress"), "{again}");

    let none = recording_to_end(None::<()>).expect_err("nothing to stop");
    assert!(
        none.to_string().contains("no recording in progress"),
        "{none}"
    );
    assert_eq!(
        recording_to_end(Some(7)).expect("the one that was running"),
        7
    );
}

#[test]
fn a_destination_devicectl_would_reject_is_refused_before_anything_starts() {
    // `screen-record` accepts only `.mp4` and answers anything else
    // with a usage error (exit 64) — measured 2026-09-19 with a `.mov`
    // path, which left an empty file and no reason.
    assert!(recording_destination(std::path::Path::new("/tmp/a.mp4")).is_ok());
    assert!(recording_destination(std::path::Path::new("/tmp/A.MP4")).is_ok());
    for bad in ["/tmp/a.mov", "/tmp/a", "/tmp/a.mp4.part"] {
        let err = recording_destination(std::path::Path::new(bad))
            .expect_err("devicectl would refuse this");
        let msg = err.to_string();
        assert!(msg.contains(".mp4") && msg.contains(bad), "{msg}");
    }
}

// What a connected iPhone on iOS 26.6.2 told `devicectl list devices`
// on 2026-09-19 — its 65 capabilities verbatim, its name, UDID, ECID
// and serial number replaced or dropped. It offers screenshots, the
// pasteboard and simulated location, and does not offer screen
// recording: asked to record anyway, devicectl answered "The
// capability "Screen Recording" is not supported by this device".
const PHONE_IOS26: &str =
    include_str!("../../tests/fixtures/devicectl/list-devices.phone-ios26.json");

#[test]
fn what_a_device_offers_is_read_from_its_capabilities() {
    assert!(device_offers(PHONE_IOS26, UDID, CAPABILITY_SCREENSHOT).expect("listed"));
    assert!(!device_offers(PHONE_IOS26, UDID, CAPABILITY_SCREEN_RECORDING).expect("listed"));
}

#[test]
fn a_device_devicectl_does_not_list_is_an_error_not_a_no() {
    let err = device_offers(
        PHONE_IOS26,
        "11111111-1111111111111111",
        CAPABILITY_SCREENSHOT,
    )
    .expect_err("not in the list");
    assert!(
        err.to_string().contains("11111111-1111111111111111"),
        "{err}"
    );
}

#[test]
fn a_phone_that_cannot_record_is_told_so_before_a_recording_is_started() {
    // `start_recording` spawns a child and returns; without this the
    // child died at once and the caller heard about it three seconds
    // later, from `stop_recording`. A success it had not earned.
    let err = recording_is_offered(PHONE_IOS26, UDID).expect_err("iOS 26.6.2 does not offer it");
    let msg = err.to_string();
    assert!(
        msg.contains("Screen Recording") && msg.contains(CAPABILITY_SCREEN_RECORDING),
        "{msg}"
    );
}

#[test]
fn a_recording_has_started_when_devicectl_says_so_and_not_before() {
    // What `screen-record` prints, in order, measured 2026-09-19. The
    // first line arrives when frames are being taken — 0.6 s after the
    // spawn on a quiet machine, several seconds on a busy one — and an
    // interrupt before it leaves an empty file and no complaint.
    assert!(says_recording_started("Recording started."));
    assert!(!says_recording_started("Display: PurpleMain"));
    assert!(!says_recording_started(
        "Press Ctrl+C to stop recording and save the video."
    ));
    assert!(!says_recording_started(""));
}

#[tokio::test]
async fn stopping_before_starting_never_reaches_the_device() {
    let err = DevicectlClient::new(UDID)
        .stop_recording()
        .await
        .expect_err("nothing was started");
    assert!(
        err.to_string().contains("no recording in progress"),
        "{err}"
    );
}

#[test]
fn an_unsuccessful_outcome_is_an_error_even_with_exit_zero() {
    let err = parse_screenshot_result(r#"{"info":{"outcome":"failure"},"result":{}}"#)
        .expect_err("failure is not a screenshot");
    assert!(err.to_string().contains("outcome"), "{err}");
}
