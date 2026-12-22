#[test]
fn what_android_refuses_is_what_the_table_says_it_refuses() {
    // Walks the table, not a list of method names. The first draft
    // of the platform table had both clipboard cells as `Works` on
    // Android because they were filled in from a research note
    // instead of from this file — which has refused them since
    // Android 10 sealed the clipboard. Nothing would have said so.
    use crate::device_control::{ACTION_PLATFORMS, Availability};
    use smix_simctl::registry::DeviceKind;

    for kind in [DeviceKind::Emulator, DeviceKind::PhysicalAndroid] {
        let idx = DeviceKind::ALL.iter().position(|k| *k == kind).unwrap();
        let mut checked = 0;
        for (action, row) in ACTION_PLATFORMS {
            if let Availability::RefusedByName { why, instead, .. } = row[idx] {
                let serial = if kind == DeviceKind::Emulator {
                    "emulator-6554"
                } else {
                    "R5CT52DF07D"
                };
                assert_eq!(
                    android_kind(serial),
                    kind,
                    "the serial shape no longer picks the column it used to"
                );
                let msg = format!("{}", refused_here(action, kind));
                assert!(
                    !msg.contains("disagree"),
                    "{action} on {kind:?}: the table and this backend disagree — {msg}"
                );
                assert!(msg.contains(why), "{action}: the refusal lost its reason");
                assert!(
                    msg.contains(instead),
                    "{action}: the refusal lost the way out"
                );
                checked += 1;
            }
        }
        // Exact, not `> 0`. The first version only walked the cells
        // that already said "refused", so flipping one to `Works`
        // simply skipped it and the test stayed green — proved by
        // flipping `pasteboard_get` and watching nothing happen. A
        // walk over a set cannot notice something leaving the set.
        // The emulator's count did not move with `location_clear`:
        // stopping a walk is something this backend can do, so that
        // cell says Works. A phone has no console to say it to, nor a
        // sensor to lay (`lay_for_orientation`, 9 since 26.16).
        let expected = if kind == DeviceKind::Emulator { 4 } else { 9 };
        assert_eq!(
            checked, expected,
            "{kind:?} refuses {expected} of these; this walk saw {checked}. Either a \
                 gap closed — say so here, deliberately — or a row quietly changed."
        );
    }
}

use super::*;

/// Spans whose length follows from the sphere itself, so a wrong
/// formula cannot agree with them by construction.
#[test]
fn haversine_matches_the_geometry() {
    let r = 6_371_000.0_f64;

    // A degree of longitude on the equator: one 360th of the great
    // circle.
    let d = haversine_metres((0.0, 0.0), (0.0, 1.0));
    assert!((d - r * std::f64::consts::PI / 180.0).abs() < 1.0, "{d}");

    // Equator to pole: a quarter of the way round.
    let d = haversine_metres((0.0, 0.0), (90.0, 0.0));
    assert!((d - r * std::f64::consts::FRAC_PI_2).abs() < 1.0, "{d}");

    // Antipodes: half. The far side is where a formula built on
    // sin(Δ/2) rather than cos(Δ) keeps its accuracy.
    let d = haversine_metres((0.0, 0.0), (0.0, 180.0));
    assert!((d - r * std::f64::consts::PI).abs() < 1.0, "{d}");

    // A meridian degree is a longitude degree on the equator, since
    // both are the same great circle.
    let d = haversine_metres((0.0, 0.0), (1.0, 0.0));
    assert!((d - r * std::f64::consts::PI / 180.0).abs() < 1.0, "{d}");
}

/// One published distance, to catch a formula that is self-consistent
/// but not about the earth.
#[test]
fn haversine_matches_a_known_route() {
    // Paris to New York, published as 5837 km.
    let d = haversine_metres((48.856_614, 2.352_222), (40.712_776, -74.005_974));
    assert!((d - 5_837_000.0).abs() < 20_000.0, "{d}");
}

#[test]
fn a_leg_of_no_length_takes_no_time() {
    let here = (35.681_236, 139.767_125);
    assert!(haversine_metres(here, here) < 0.001);
}

#[tokio::test]
async fn a_route_needs_somewhere_to_go() {
    let device = AndroidDeviceControl::new();
    let err = device
        .location_start("emulator-6554", &[(35.0, 139.0)], None)
        .await
        .expect_err("one waypoint is not a route");
    assert!(err.to_string().contains("≥2 waypoints"), "{err}");
}

#[tokio::test]
async fn a_route_walked_at_zero_speed_never_arrives() {
    let device = AndroidDeviceControl::new();
    let err = device
        .location_start("emulator-6554", &[(35.0, 139.0), (36.0, 140.0)], Some(0.0))
        .await
        .expect_err("zero speed would divide by zero and tick forever");
    assert!(err.to_string().contains("positive"), "{err}");
}

/// Android has no keychain to clear, and saying so is the call's answer:
/// a reset that succeeds without doing anything hands the next step a
/// signed-in app and blames that step.
#[tokio::test]
async fn a_keychain_reset_is_refused_on_both_kinds_of_android_device() {
    let device = AndroidDeviceControl::new();
    for (serial, kind) in [
        ("emulator-6554", smix_simctl::registry::DeviceKind::Emulator),
        (
            "R5CT52DF07D",
            smix_simctl::registry::DeviceKind::PhysicalAndroid,
        ),
    ] {
        let err = device
            .keychain_reset(serial)
            .await
            .expect_err("a keychain reset on Android must be refused");
        assert_eq!(
            err.to_string(),
            refused_here("keychain_reset", kind).to_string(),
            "{serial}"
        );
    }
}

/// A handset is refused in the words `smix sim push` prints, before adb is
/// asked anything; an emulator is not refused.
#[tokio::test]
async fn a_push_is_refused_on_a_handset_alone() {
    use smix_simctl::registry::DeviceKind;
    let device = AndroidDeviceControl::new();
    let dir = tempfile::tempdir().expect("a directory");
    let file = dir.path().join("push.apns");
    std::fs::write(&file, r#"{"aps":{"alert":"x"}}"#).expect("the payload is written");
    let file = file.to_str().expect("utf-8");
    let push = |serial| device.send_push(serial, "com.example.app", file);

    const HANDSET: &str = "R5CX00FAKE01";
    let refused = push(HANDSET).await.expect_err("a handset takes no push");
    let cell = crate::device_control::availability("send_push", DeviceKind::PhysicalAndroid);
    let why = cell.and_then(|cell| cell.refusal(HANDSET));
    assert!(why.is_some(), "the table says {cell:?}");
    assert!(
        matches!(&refused, DeviceControlError::NotForThisKind { why: said } if Some(said) == why.as_ref()),
        "{refused:?}"
    );

    let sent = push("emulator-5998").await.expect_err("nothing runs there");
    assert!(
        !matches!(sent, DeviceControlError::NotForThisKind { .. }),
        "{sent:?}"
    );
}
