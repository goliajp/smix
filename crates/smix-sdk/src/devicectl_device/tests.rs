#[test]
fn every_refusal_this_backend_makes_comes_from_the_table() {
    // Walks the table rather than a list of method names: a list
    // here would be the second copy the table was built to remove,
    // and it would be the copy that went stale.
    use crate::device_control::{ACTION_PLATFORMS, Availability};
    use smix_simctl::registry::DeviceKind;

    let idx = DeviceKind::ALL
        .iter()
        .position(|k| *k == DeviceKind::PhysicalIos)
        .expect("PhysicalIos is a kind");

    let mut checked = 0;
    for (action, row) in ACTION_PLATFORMS {
        if let Availability::RefusedByName { why, instead, .. } = row[idx] {
            let msg = format!("{}", refused(action));
            assert!(
                !msg.contains("disagree"),
                "{action}: the table and this backend disagree — {msg}"
            );
            assert!(
                msg.contains(why),
                "{action}: the refusal lost its reason — {msg}"
            );
            assert!(
                msg.contains(instead),
                "{action}: the refusal lost the way out — {msg}"
            );
            checked += 1;
        }
    }
    // Exact, not a floor. `>=` would have let a row quietly vanish
    // and still passed. The number is a fact about the devices —
    // fifteen actions with no counterpart
    // (research/physical-device-obtainability.md §R4), plus
    // `terminate` and `capture_bgra`, which devicectl refuses for
    // reasons of its own — so if it moves, either a gap closed (say
    // so here, deliberately) or a row went missing.
    //
    // 17 until 10.2. Three gaps closed then, deliberately: Xcode 27's
    // devicectl grew `capture screenshot` and `capture screen-record`,
    // and `screenshot`, `start_recording` and `stop_recording` are
    // driven through them — the first read back on an iPhone, the
    // pair refused by name on a phone that does not offer recording.
    //
    // 14 until the same release closed two more: `pasteboard_set` and
    // `pasteboard_get` go through `device pasteboard copy` / `paste`,
    // written and read back byte for byte on an iPhone.
    //
    // 12 until `location_set` and `location_start` followed, through
    // `device simulate location coordinate` / `route`.
    //
    // 10 until `reverse_port` and `reverse_port_remove` arrived in
    // the same release. Those two move the count the other way and
    // they are not a gap: a phone refuses them because Apple's USB
    // channel has no reverse direction for anything to drive, so
    // there is no verb for devicectl to grow.
    //
    // 16 as of the release that added `wake`, `set_stay_awake`,
    // `frontmost_app` and `crash_reports`. Like the two above these
    // move the count up without being a gap: no devicectl verb
    // changes a device's power state or names its frontmost app,
    // and its crash reports stay on the device.
    //
    // 17 since 26.16 added `lay_for_orientation`: an iPhone's motion
    // sensor cannot be set from outside, and the runner's turn is the
    // whole of a turn there, so this is not a gap either.
    assert_eq!(
        checked, 17,
        "the phone refuses 17 of these; this says {checked}"
    );
}

use super::*;

// The shape of a phone's UDID and the identity of none. These tests
// used to carry a real one, and the day a method went from refusing
// to working the suite dialled the phone it named — a screenshot, then
// a recording. A test that must not reach a device should not be able
// to.
const UDID: &str = "00000000-0000000000000000";

fn client() -> DevicectlClient {
    DevicectlClient::new(UDID)
}

#[test]
fn every_form_names_the_device() {
    // A devicectl call without --device acts on whichever paired
    // device it likes. The adb equivalent of this mistake has already
    // wiped a phone in this project's history.
    let c = client();
    let forms = [
        c.argv(DevicectlVerb::Launch {
            bundle_id: "com.example.app",
            args: &[],
        }),
        c.argv(DevicectlVerb::OpenUrl {
            bundle_id: "com.example.app",
            url: "example://x",
        }),
        c.argv(DevicectlVerb::Terminate { pid: 42 }),
        c.argv(DevicectlVerb::Install {
            app_path: "/tmp/a.app",
        }),
        c.argv(DevicectlVerb::Uninstall {
            bundle_id: "com.example.app",
        }),
        c.argv(DevicectlVerb::ListApps),
    ];
    for f in &forms {
        let i = f.iter().position(|a| a == "--device");
        assert!(i.is_some(), "form without --device: {f:?}");
        assert_eq!(f[i.unwrap() + 1], UDID, "wrong device in {f:?}");
    }
}

#[test]
fn a_deeplink_goes_through_payload_url() {
    // The only path a phone has for deeplinks.
    let a = client().argv(DevicectlVerb::OpenUrl {
        bundle_id: "com.example.app",
        url: "example://open?id=7",
    });
    let i = a
        .iter()
        .position(|x| x == "--payload-url")
        .expect("--payload-url");
    assert_eq!(a[i + 1], "example://open?id=7");
}

#[test]
fn install_and_uninstall_use_the_app_subcommand() {
    let c = client();
    let ins = c.argv(DevicectlVerb::Install {
        app_path: "/tmp/a.app",
    });
    assert_eq!(&ins[..3], &["device", "install", "app"]);
    let un = c.argv(DevicectlVerb::Uninstall {
        bundle_id: "com.example.app",
    });
    assert_eq!(&un[..3], &["device", "uninstall", "app"]);
}

#[tokio::test]
async fn what_a_phone_cannot_do_is_refused_with_a_reason_and_a_way_forward() {
    // Three things every refusal owes: what, why, and what instead.
    // A message with only the first is a dead end.
    let c = client();
    let refusals: Vec<(&str, String)> = vec![
        ("keychain_reset", err(c.keychain_reset(UDID).await)),
        // `start_recording` left this list when it stopped being a
        // refusal. Calling it here started a real recording on a
        // phone that happened to be plugged in — a unit test may
        // only call what refuses before dialling.
        ("add_media", err(c.add_media(UDID, &[]).await)),
        ("send_push", err(c.send_push(UDID, "b", "p").await)),
    ];
    for (name, msg) in refusals {
        assert!(
            msg.contains("not available on a physical device"),
            "{name} did not say it is a device limit: {msg}"
        );
        assert!(
            msg.contains("Instead:"),
            "{name} gave no way forward: {msg}"
        );
        assert!(
            msg.len() > 80,
            "{name}'s refusal is too terse to act on: {msg}"
        );
    }
}

#[tokio::test]
async fn nothing_returns_a_success_it_did_not_earn() {
    // The rule §9#1 exists for: a silent no-op hands back a success,
    // the caller believes the state changed, and every assertion
    // after that is measuring a lie. No device is touched here —
    // these all refuse before reaching one.
    let c = client();
    assert!(c.keychain_reset(UDID).await.is_err());
    assert!(c.privacy_reset_all(UDID, "b").await.is_err());
    assert!(c.clear_app_sandbox(UDID, "b").await.is_err());
    assert!(c.user_defaults_delete(UDID, "b", "k").await.is_err());
    assert!(c.stop_recording().await.is_err());
    // `screenshot` left this list when it stopped being a refusal:
    // an implemented method dials the device, and nothing in a unit
    // test may. Its argv and its parser are tested below instead.
}

#[test]
fn it_does_not_pretend_to_be_a_simulator() {
    assert!(client().as_ios_simctl().is_none());
    assert_eq!(client().platform(), smix_driver::Platform::Ios);
}

#[test]
fn a_pid_is_read_out_of_the_launch_output() {
    assert_eq!(
        parse_pid("Launched application with com.example.app bundle identifier, pid: 1234."),
        Some(1234)
    );
    assert_eq!(parse_pid("nothing useful here"), None);
}

#[test]
fn a_pid_is_read_out_of_the_json_xcode_27_prints() {
    // Verbatim from an iOS 27 simulator, where the prose says only
    // "Launched application with <id> bundle identifier."
    let json = include_str!("../../tests/fixtures/devicectl/launch.sim-ios27.json");
    assert_eq!(launched_pid(json), Some(12507));
    assert_eq!(
        launched_pid("Launched application with com.apple.Preferences bundle identifier."),
        None
    );
    assert_eq!(
        launched_pid("Launched application with com.example.app bundle identifier, pid: 1234."),
        Some(1234)
    );
}

fn err<T>(r: Result<T, DeviceControlError>) -> String {
    match r {
        Ok(_) => panic!("expected a refusal, got Ok"),
        Err(e) => e.to_string(),
    }
}
