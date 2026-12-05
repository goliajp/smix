//! `DeviceControl` for a physical iOS device, over `xcrun devicectl`.
//!
//! This implementation is mostly refusals, and that is the honest shape.
//! A simulator can be erased, have its keychain reset, have media pushed
//! into its library and its screen recorded — because it is a directory
//! on a Mac wearing a phone costume. A phone is a phone. Apple exposes
//! six of those operations to `devicectl` and no more. A per-capability
//! survey on 2026-08-06 measured the rest: of the 25 device operations
//! smix offers on a simulator, six are reachable through `devicectl`, two
//! come from the runner, two do not apply to a phone at all (`boot` and
//! `shutdown` — a phone that is on is on), and **fifteen have no
//! equivalent**. Not a harder path: no path. `erase`, `recordVideo`,
//! `location_set` and the pasteboard were among the fifteen.
//!
//! That survey was of Xcode 26. Xcode 27's `devicectl` grew `capture`,
//! `pasteboard` and `simulate location`, and the screenshot, the
//! recording pair, the two pasteboard actions and the two location
//! actions are carried out here now; the table in
//! `device_control` holds the current count, and a test holds this file
//! against it.
//!
//! So the design question is not "how do we cover the gap" but "what does
//! smix say when asked for something a phone cannot do". §9#1's third
//! constraint answers it: **loud error, never a silent no-op**. Quietly
//! doing nothing on a device is worse than refusing — the caller gets a
//! success, believes the state changed, and every assertion after that is
//! measuring a lie.
//!
//! What is *not* missing is the part that matters most: sense and act
//! both go through the XCUITest runner, not through here. Tapping,
//! typing, reading the tree and taking screenshots work on a phone
//! exactly as they do on a simulator — proven end to end on 2026-08-06.

use std::path::Path;

mod parse;
use parse::*;
mod recording;
pub use parse::{
    CAPABILITY_PASTEBOARD, ScreenshotResult, parse_screenshot_result, pasteboard_text,
};
use recording::*;
mod client;
mod control;

use async_trait::async_trait;
use smix_simctl::{DeviceControlError, SimctlClient};

use crate::device_control::{CrashReport, DeviceControl, Frontmost, Permission, PermissionAction};

/// A physical iOS device, driven through `xcrun devicectl`.
pub struct DevicectlClient {
    udid: String,
    /// `stop_recording` takes no device and no path — the trait assumes
    /// the implementation remembers. What there is to remember is the
    /// `devicectl … screen-record` child, which writes until it is told
    /// to stop. Same shape as the simulator's and Android's.
    recording: tokio::sync::Mutex<Option<DevicectlRecording>>,
    /// `None` is the general pasteboard — the one the user copies to.
    pasteboard: Option<String>,
}

/// A recording in progress: the child doing it, where it writes, and
/// where what it says goes.
struct DevicectlRecording {
    child: tokio::process::Child,
    /// Held, not read: the child prints a few lines when it stops, and
    /// a closed pipe would hand it SIGPIPE while it is saving the movie.
    _said: tokio::io::BufReader<tokio::process::ChildStdout>,
    path: std::path::PathBuf,
    /// The child's stderr, in a file rather than a pipe: a pipe nobody
    /// reads fills, and a full pipe stops the recording it belongs to.
    complaints: std::path::PathBuf,
}

/// CoreDevice's name for "this device can be screenshotted".
pub const CAPABILITY_SCREENSHOT: &str = "com.apple.coredevice.feature.capturescreenshot";
/// CoreDevice's name for "this device's screen can be recorded". Measured
/// 2026-09-19: a booted simulator lists it and records; a connected phone
/// on iOS 26.6.2 does not list it and devicectl refuses to record it. A
/// device that is shut down or disconnected lists almost nothing, so the
/// question only means something once the device is reachable.
pub const CAPABILITY_SCREEN_RECORDING: &str = "com.apple.coredevice.feature.screenrecording";

/// Does the device with this UDID list `feature` among its capabilities?
///
/// Read from `devicectl list devices --json-output`: `properties.hardware.
/// udid` to find the device — not `hardwareProperties`, which JSON version
/// 5 deprecates — and `capabilities[].featureIdentifier` for the answer.
/// A device that is not in the list is an error, not a "no": the list did
/// not say the device cannot, it said nothing about the device at all.
pub fn device_offers(json: &str, udid: &str, feature: &str) -> Result<bool, DeviceControlError> {
    let malformed = |detail: String| DeviceControlError::Malformed {
        subcommand: "devicectl list devices".into(),
        detail,
    };
    let doc: serde_json::Value =
        serde_json::from_str(json).map_err(|e| malformed(e.to_string()))?;
    let devices = doc["result"]["devices"]
        .as_array()
        .ok_or_else(|| malformed("result.devices is missing or not a list".into()))?;
    let device = devices
        .iter()
        .find(|d| d["properties"]["hardware"]["udid"].as_str() == Some(udid))
        .ok_or_else(|| {
            malformed(format!(
                "{udid} is not among the {} device(s) devicectl lists",
                devices.len()
            ))
        })?;
    let offered = device["capabilities"].as_array().is_some_and(|caps| {
        caps.iter()
            .any(|c| c["featureIdentifier"].as_str() == Some(feature))
    });
    Ok(offered)
}

/// Say no, with the three things a refusal owes the reader.
///
/// What was refused, why it cannot work here, and what to do instead. A
/// message with only the first is a dead end; smix's own guards learned
/// this twice already (`adb-guard`'s remedy line, the destructive-action
/// gate naming `allow-destructive`).
pub(crate) fn refused(action: &str) -> DeviceControlError {
    use crate::device_control::{Availability, availability};
    use smix_simctl::registry::DeviceKind;

    match availability(action, DeviceKind::PhysicalIos) {
        Some(Availability::RefusedByName { why, instead }) => DeviceControlError::non_zero_exit(
            action,
            -1,
            format!(
                "{action} is not available on a physical device: {why}\n\
                 Instead: {instead}"
            )
            .as_str(),
        ),
        // The table says this works here and this code refuses it. One of
        // them is wrong and neither can be trusted, so the message says
        // so rather than inventing a reason — the seventeen sentences
        // that used to live in these method bodies were exactly the kind
        // of second copy that drifts (`code/derive-dont-copy`).
        other => DeviceControlError::non_zero_exit(
            action,
            -1,
            format!(
                "{action} was refused on a physical device, but the platform table \
                 says {other:?}. The table and this code disagree; fix one."
            )
            .as_str(),
        ),
    }
}

/// The `devicectl` operations smix uses.
///
/// A closed set, and no count written beside it — a count is a list with
/// one entry, and this one went stale the day Xcode 27's devicectl grew
/// `capture`. Naming them as a closed set keeps the argv builder honest:
/// a new one has to be added here, and adding it means finding it in
/// `devicectl --help` first.
#[derive(Debug, Clone, Copy)]
pub enum DevicectlVerb<'a> {
    /// Start an app.
    Launch {
        /// Bundle id.
        bundle_id: &'a str,
        /// Process arguments.
        args: &'a [String],
    },
    /// Start an app on a URL. The only deeplink path a phone has.
    OpenUrl {
        /// Bundle id.
        bundle_id: &'a str,
        /// The URL to hand it.
        url: &'a str,
    },
    /// Stop a process by pid.
    Terminate {
        /// Process id on the device.
        pid: u32,
    },
    /// Install a `.app` bundle.
    Install {
        /// Path on the host.
        app_path: &'a str,
    },
    /// Remove an app.
    Uninstall {
        /// Bundle id.
        bundle_id: &'a str,
    },
    /// List what is installed.
    ListApps,
    /// Write the screen to a file. `devicectl` refuses without a
    /// destination, and says what it captured only in the JSON.
    Screenshot {
        /// Where the PNG goes, on this machine.
        destination: &'a str,
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Every device devicectl knows, with what each can do.
    ListDevices {
        /// Where devicectl writes the list.
        json_output: &'a str,
    },
    /// Record the screen to a file until interrupted.
    ScreenRecord {
        /// Where the movie goes, on this machine.
        destination: &'a str,
    },
    /// Hold the device at one coordinate until cleared.
    LocationCoordinate {
        /// Degrees north.
        latitude: f64,
        /// Degrees east.
        longitude: f64,
        /// Where devicectl writes what it set.
        json_output: &'a str,
    },
    /// Move the device along the route a file describes. Returns at once;
    /// the device keeps travelling.
    LocationRoute {
        /// The route, in devicectl's own JSON.
        route_file: &'a str,
        /// Where devicectl writes what it started.
        json_output: &'a str,
    },
    /// Stop simulating, and give the device its own location back.
    LocationClear {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Put text on the device's pasteboard. The text arrives on stdin.
    PasteboardCopy {
        /// Where devicectl writes what it did.
        json_output: &'a str,
    },
    /// Read text off the device's pasteboard. The text is stdout, which
    /// is why the JSON can only go to a file.
    PasteboardPaste {
        /// Where devicectl writes what it read.
        json_output: &'a str,
    },
}

/// The simulated-location capability, as a device lists it.
pub const CAPABILITY_SIMULATE_LOCATION: &str = "com.apple.coredevice.feature.simulatelocation";

/// What `simctl location start` does when told no speed and no update
/// rule (`simctl help location`): 20 m/s, a fix every second. devicectl
/// has no defaults — a route without all three is a bare validation
/// error — so the same trait call is given the same meaning here.
const ROUTE_DEFAULT_SPEED_MPS: f64 = 20.0;
const ROUTE_UPDATE_INTERVAL_S: f64 = 1.0;

/// Two paths in the temp dir that nothing else is using: the pid keeps
/// processes apart and the nanoseconds keep calls apart.
fn capture_scratch(extension: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let stem = format!("smix-devicectl-{}-{nanos}", std::process::id());
    let dir = std::env::temp_dir();
    (
        dir.join(format!("{stem}.{extension}")),
        dir.join(format!("{stem}.json")),
    )
}

/// Run `xcrun devicectl` and return stdout.
///
/// One funnel, like `simctl_capture_env` — so there is one place that
/// knows how the tool is invoked, and one place to record it.
async fn run(args: &[String]) -> Result<String, DeviceControlError> {
    let mut cmd = tokio::process::Command::new("xcrun");
    cmd.arg("devicectl");
    for a in args {
        cmd.arg(a);
    }
    let out = succeeded(args, cmd.output().await?)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `run` for the verbs whose stdin or stdout is the user's data: the
/// bytes go in and come back as they are, never through a lossy string.
async fn run_feeding(args: &[String], stdin: &[u8]) -> Result<Vec<u8>, DeviceControlError> {
    use tokio::io::AsyncWriteExt;

    let mut child = tokio::process::Command::new("xcrun")
        .arg("devicectl")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdin.take().expect("stdin was piped two lines up");
    let written = pipe.write_all(stdin).await;
    // devicectl reads to end of input; the pipe has to close for it to go on.
    drop(pipe);
    // A devicectl that refuses before reading closes the pipe, and its
    // stderr says why — a broken pipe does not. Its exit is asked first.
    let out = succeeded(args, child.wait_with_output().await?)?;
    written?;
    Ok(out.stdout)
}

fn succeeded(
    args: &[String],
    out: std::process::Output,
) -> Result<std::process::Output, DeviceControlError> {
    if out.status.success() {
        return Ok(out);
    }
    Err(DeviceControlError::non_zero_exit(
        args.first().map_or("devicectl", String::as_str),
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).as_ref(),
    ))
}

/// Pull a pid out of `devicectl process launch` output.
#[cfg(test)]
mod tests {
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
            if let Availability::RefusedByName { why, instead } = row[idx] {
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
        let json = include_str!("../tests/fixtures/devicectl/launch.sim-ios27.json");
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
}

#[cfg(test)]
mod parity_tests {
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
                None => {
                    unaccounted.push(format!("{name}: returned Ok — a success it did not earn"))
                }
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
}

#[cfg(test)]
mod capture_tests {
    use super::*;

    const UDID: &str = "00000000-0000000000000000";

    // Recorded from `xcrun devicectl device capture screenshot` against a
    // booted simulator on 2026-09-19 (Xcode 27, JSON version 5). The
    // phone's answer has the same shape; devicectl does not distinguish.
    const SCREENSHOT_JSON: &str = include_str!("../tests/fixtures/devicectl/screenshot.sim.json");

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
        include_str!("../tests/fixtures/devicectl/list-devices.phone-ios26.json");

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
        let err =
            recording_is_offered(PHONE_IOS26, UDID).expect_err("iOS 26.6.2 does not offer it");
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
}

#[cfg(test)]
mod pasteboard_tests {
    use super::*;

    const UDID: &str = "00000000-0000000000000000";
    const PASTE_TEXT: &str =
        include_str!("../tests/fixtures/devicectl/pasteboard-paste.text.sim.json");
    const PASTE_NO_TEXT: &str =
        include_str!("../tests/fixtures/devicectl/pasteboard-paste.no-text.sim.json");

    // 30 bytes, as the fixture's contentSize says: multi-byte characters
    // and an inner newline, no trailing one.
    const THIRTY_BYTES: &str = "smix 剪贴板\nsecond line ✓";

    #[test]
    fn copy_and_paste_name_the_device_and_only_name_a_pasteboard_when_told_to() {
        let general = DevicectlClient::new(UDID);
        assert_eq!(
            general.argv(DevicectlVerb::PasteboardCopy {
                json_output: "/tmp/a.json"
            }),
            [
                "device",
                "pasteboard",
                "copy",
                "--device",
                UDID,
                "--json-output",
                "/tmp/a.json"
            ]
        );
        let named = DevicectlClient::new(UDID).on_pasteboard("smix.e2e.probe");
        assert_eq!(
            named.argv(DevicectlVerb::PasteboardPaste {
                json_output: "/tmp/a.json"
            }),
            [
                "device",
                "pasteboard",
                "paste",
                "--device",
                UDID,
                "--device-pasteboard",
                "smix.e2e.probe",
                "--json-output",
                "/tmp/a.json"
            ]
        );
    }

    #[test]
    fn what_was_pasted_is_the_bytes_devicectl_says_it_sent() {
        assert_eq!(THIRTY_BYTES.len(), 30);
        let text = pasteboard_text(THIRTY_BYTES.as_bytes().to_vec(), PASTE_TEXT).expect("30 of 30");
        assert_eq!(text, THIRTY_BYTES);

        let short = pasteboard_text(THIRTY_BYTES.as_bytes()[..29].to_vec(), PASTE_TEXT)
            .expect_err("29 bytes against a contentSize of 30");
        assert!(short.to_string().contains("contentSize"), "{short}");
    }

    #[test]
    fn a_pasteboard_with_no_text_on_it_reads_as_empty() {
        assert_eq!(
            pasteboard_text(Vec::new(), PASTE_NO_TEXT).expect("empty"),
            ""
        );
    }

    #[test]
    fn bytes_that_are_not_text_are_not_turned_into_text() {
        let json = r#"{"info":{"outcome":"success"},"result":{"contentSize":2}}"#;
        let err = pasteboard_text(vec![0xff, 0xfe], json).expect_err("not UTF-8");
        assert!(err.to_string().contains("UTF-8"), "{err}");
    }
}

#[cfg(test)]
mod location_tests {
    use super::*;

    const UDID: &str = "00000000-0000000000000000";
    const COORDINATE: &str =
        include_str!("../tests/fixtures/devicectl/location-coordinate.sim.json");
    const ROUTE: &str = include_str!("../tests/fixtures/devicectl/location-route.sim.json");

    #[test]
    fn a_negative_coordinate_is_attached_to_its_flag() {
        // `--longitude -122.4194` is refused: devicectl reads the value
        // as another option. Only a device could say so; this holds the
        // form that device accepted.
        let c = DevicectlClient::new(UDID);
        assert_eq!(
            c.argv(DevicectlVerb::LocationCoordinate {
                latitude: 37.7749,
                longitude: -122.4194,
                json_output: "/tmp/a.json"
            }),
            [
                "device",
                "simulate",
                "location",
                "coordinate",
                "--device",
                UDID,
                "--latitude=37.7749",
                "--longitude=-122.4194",
                "--json-output",
                "/tmp/a.json"
            ]
        );
        assert_eq!(
            c.argv(DevicectlVerb::LocationRoute {
                route_file: "/tmp/r.json",
                json_output: "/tmp/a.json"
            }),
            [
                "device",
                "simulate",
                "location",
                "route",
                "--device",
                UDID,
                "--route-file",
                "/tmp/r.json",
                "--json-output",
                "/tmp/a.json"
            ]
        );
    }

    #[test]
    fn clearing_a_location_names_the_device_and_asks_for_the_answer() {
        let c = DevicectlClient::new(UDID);
        assert_eq!(
            c.argv(DevicectlVerb::LocationClear {
                json_output: "/tmp/a.json"
            }),
            [
                "device",
                "simulate",
                "location",
                "clear",
                "--device",
                UDID,
                "--json-output",
                "/tmp/a.json"
            ]
        );
    }

    #[test]
    fn a_clear_that_the_device_did_not_accept_is_not_a_clear() {
        // `cleared: true` is devicectl saying it carried the instruction
        // out — it answers that with nothing being simulated too, so it
        // is not a reading of the device. What it can still catch is the
        // shape changing under us, which is why the field is read rather
        // than the exit code trusted.
        let ok = r#"{"info":{"outcome":"success"},"result":{"cleared":true}}"#;
        assert!(clear_echo_agrees(ok).is_ok());

        let refused = r#"{"info":{"outcome":"success"},"result":{"cleared":false}}"#;
        let said = format!("{:?}", clear_echo_agrees(refused).unwrap_err());
        assert!(
            said.contains("cleared"),
            "the failure does not say what devicectl answered: {said}"
        );

        let shapeless = r#"{"info":{"outcome":"success"},"result":{}}"#;
        assert!(
            clear_echo_agrees(shapeless).is_err(),
            "a result with no `cleared` field was read as a successful clear"
        );
    }

    #[test]
    fn a_route_is_written_the_way_devicectl_reads_one() {
        let points = [(-33.8688, 151.2093), (-33.9, 151.3)];
        let doc: serde_json::Value =
            serde_json::from_str(&route_file_json(&points, Some(5.0)).expect("two points"))
                .expect("it is JSON");
        assert_eq!(doc["mode"], "interval");
        assert_eq!(doc["interval"], 1.0);
        assert_eq!(doc["speed"], 5.0);
        assert_eq!(doc["waypoints"][0]["latitude"], -33.8688);
        assert_eq!(doc["waypoints"][1]["longitude"], 151.3);
        assert_eq!(doc["waypoints"].as_array().map(Vec::len), Some(2));

        let unhurried: serde_json::Value =
            serde_json::from_str(&route_file_json(&points, None).expect("two points"))
                .expect("it is JSON");
        assert_eq!(unhurried["speed"], 20.0);

        let one = route_file_json(&points[..1], None).expect_err("one point is not a route");
        assert!(one.to_string().contains("waypoints"), "{one}");
    }

    #[test]
    fn what_devicectl_says_it_set_is_held_against_what_was_sent() {
        assert!(location_echo_agrees(COORDINATE, 37.7749, -122.4194).is_ok());
        let swapped =
            location_echo_agrees(COORDINATE, -122.4194, 37.7749).expect_err("the other way round");
        let msg = swapped.to_string();
        assert!(
            msg.contains("37.7749") && msg.contains("-122.4194"),
            "{msg}"
        );

        assert!(route_echo_agrees(ROUTE, 2, 20.0).is_ok());
        assert!(route_echo_agrees(ROUTE, 3, 20.0).is_err());
        assert!(route_echo_agrees(ROUTE, 2, 5.0).is_err());
    }
}
