use super::*;

#[test]
fn a_push_dropped_for_an_app_never_answered_says_both_ways_that_happens() {
    // simctl reads the same for an app that never asked and for one
    // whose answer was reset, so the sentence cannot pick one
    let said = not_allowed("U", "a.b", Some(Authorization::NotDetermined));
    assert_eq!(
        said,
        "a.b may not show notifications on U (it has not asked, or its answer was reset), \
         so the simulator drops the push; `smix sim permission --device U --app a.b \
         notifications allow` allows it"
    );
}

/// A push taken by each kind of device, and by one the registry does
/// not know, is never verified and says why.
#[test]
fn every_accepted_push_ends_in_a_result_that_says_it_was_not_read() {
    use crate::outcome::held::{devices, held};
    let mut built = 0;
    for device in devices().into_iter().map(Some).chain([None]) {
        let at = format!("{device:?}");
        held("sim push", false, &at, || accepted(device));
        built += 1;
    }
    assert_eq!(built, 5);
}

#[test]
fn a_way_smix_cannot_deliver_is_refused_before_the_payload_is_read() {
    let refused = payload_for(Some(Via::Fcm), || {
        panic!("the payload was read before `--via` was judged")
    })
    .expect_err("smix cannot send through FCM");
    let Refused::Via(said) = &refused else {
        panic!("{refused:?}");
    };
    // what was typed is at fault, and the sentence is as it was
    let f = failure(&refused);
    assert_eq!(f.cause(), Cause::Flow);
    assert_eq!(f.message(), format!("push: {said}"));
    assert!(said.starts_with("--via fcm: "), "{said}");
    // what each platform does without it, not one platform's way for both
    assert!(
        said.contains("simctl push") && said.contains("broadcast"),
        "{said}"
    );
    assert_eq!(
        payload_for(None, || Ok("{}".into())).expect("left out, the payload is read"),
        "{}"
    );
}

#[test]
fn a_nested_payload_is_kept_and_the_target_key_dropped() {
    let out = apns(
        r#"{"Simulator Target Bundle":"a.b","aps":{"alert":{"title":"T"}},"body":{"x":{"y":[1]}}}"#,
        "a.b",
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["body"]["x"]["y"][0], 1);
    assert!(v.get("Simulator Target Bundle").is_none());
}

#[test]
fn a_payload_apns_would_not_take_says_why() {
    let why = |p: &str| apns(p, "a.b").unwrap_err();
    assert!(why("nope").contains("not JSON"));
    assert!(why("[]").contains("not a JSON object"));
    assert!(why("{}").contains("`aps`"));
    assert!(why(r#"{"aps":"x"}"#).contains("not an object"));
    assert!(why(r#"{"aps":{},"Simulator Target Bundle":"c"}"#).contains("--app"));
    let long = format!(r#"{{"aps":{{}},"x":"{}"}}"#, "a".repeat(5000));
    assert!(why(&long).contains("bytes"));
}

#[test]
fn each_refusal_says_whose_it_is_and_a_payload_s_says_it_is_the_payload() {
    let all = [
        Refused::Unread("x".into()),
        Refused::Via("x".into()),
        Refused::Push(PushRefused::Payload("x".into())),
        Refused::Push(PushRefused::NotInstalled("x".into())),
        Refused::Push(PushRefused::NotAllowed("x".into())),
        Refused::Push(PushRefused::NoReceiver("x".into())),
        Refused::Push(PushRefused::Stopped("x".into())),
        Refused::Push(PushRefused::NoRoot("x".into())),
        Refused::Push(PushRefused::Adb {
            error: smix_adb::AdbError::BinaryNotFound,
            hint: Some("h".into()),
        }),
        Refused::Push(PushRefused::Adb {
            error: smix_adb::AdbError::NonZeroExit {
                subcommand: "shell su".into(),
                serial: None,
                code: 1,
                stderr: "x".into(),
            },
            hint: None,
        }),
        Refused::Push(PushRefused::Simctl(smix_simctl::DeviceControlError::Spawn(
            std::io::Error::other("x"),
        ))),
        Refused::Push(PushRefused::Simctl(
            smix_simctl::DeviceControlError::NonZeroExit {
                subcommand: "push".into(),
                argv: vec!["xcrun".into(), "simctl".into(), "push".into()],
                code: 1,
                stderr: "x".into(),
                wall_ms: 3,
            },
        )),
    ];
    // this held 1, 4, 5 and 6, a code for each: 4 and 6 are what a run
    // exits with for an invalid flow and a missing runner, so every
    // refusal exits 1 and which one it was is in the failure
    let said = all.each_ref().map(|why| {
        let f = failure(why);
        (f.cause(), f.message().to_string())
    });
    assert_eq!(
        said,
        [
            (Cause::Host, "push: payload: x".to_string()),
            (Cause::Flow, "push: x".to_string()),
            (Cause::Flow, "push: payload: x".to_string()),
            (Cause::App, "push: x".to_string()),
            (Cause::Device, "push: x".to_string()),
            (Cause::App, "push: x".to_string()),
            (Cause::Device, "push: x".to_string()),
            (Cause::Device, "push: x".to_string()),
            (
                Cause::Host,
                "push: adb binary not found in PATH; install Android SDK platform-tools; h"
                    .to_string(),
            ),
            (Cause::Unknown, "push: adb shell su exited 1: x".to_string()),
            (Cause::Host, "push: spawn failed: x".to_string()),
            (
                Cause::Unknown,
                "push: xcrun simctl push exited 1 (3ms): x".to_string()
            ),
        ]
    );
}
