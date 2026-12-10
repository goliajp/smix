//! `hardware-keyboard`: whether an iPhone or iPad simulator has a hardware
//! keyboard connected. Set through CoreSimulator on the Mac and written
//! down on this machine, read through a runner on the device: nothing
//! outside the device reports it, and a device can report a keyboard
//! nobody set through smix.

use std::path::{Path, PathBuf};

use smix_runner_client::{
    Focus, HardwareKeyboard, HttpRunnerClient, KeyboardState, RunnerTransportError,
};

use smix_lease::owners::keyboard as record;

use super::key::Key;
use crate::CliError;

/// Why Android has no such setting.
pub(super) const NOT_ON_ANDROID: &str = "this is an iPhone or iPad simulator's hardware keyboard; an emulator takes \
     `smix press-key` keys and combinations without connecting one";

/// Why the setting is not one of this machine's defaults.
pub(super) fn not_a_default(key: Key) -> Option<&'static str> {
    (key == Key::HardwareKeyboard).then_some(
        "a connected keyboard is a device's state, read through a runner, and a boot has no \
         runner up to read it; set it on the device after `smix runner up`",
    )
}

/// Why the simulator whose runtime is `runtime` takes no hardware keyboard
/// from smix: only an iPhone's or iPad's is measured.
pub(super) fn refused_on(udid: &str, runtime: Option<&str>) -> Option<String> {
    let kind = match runtime {
        Some(r) if r.contains("SimRuntime.iOS") => return None,
        Some(r) if r.contains("SimRuntime.watchOS") => "an Apple Watch simulator",
        Some(r) if r.contains("SimRuntime.tvOS") => "an Apple TV simulator",
        Some(r) if r.contains("SimRuntime.xrOS") => "an Apple Vision Pro simulator",
        Some(_) => "not an iPhone or iPad simulator",
        None => "not a simulator simctl lists with a runtime",
    };
    Some(format!(
        "hardware-keyboard: {udid} is {kind}; connecting a hardware keyboard is measured on \
         iPhone and iPad simulators only, and smix sets it nowhere else"
    ))
}

/// Where this machine keeps which simulators had a keyboard set on.
fn machine() -> Result<PathBuf, String> {
    smix_lease::store::machine_root().ok_or_else(|| {
        "hardware-keyboard: this machine has no directory for smix's records (none of \
         SMIX_MACHINE_DIR, XDG_DATA_HOME and HOME is set), and a keyboard set on through smix \
         is written down there"
            .to_string()
    })
}

/// Write down under `machine` that the keyboard of `udid` was set on
/// through smix, or that it no longer is.
fn written_down(machine: &Path, udid: &str, on: bool) -> Result<(), CliError> {
    let (done, word) = if on {
        (record::record_set(machine, udid), "on")
    } else {
        (record::forget_set(machine, udid), "off")
    };
    done.map_err(|e| {
        let said = format!(
            "hardware-keyboard was set to {word} on {udid}, and that could not be written \
             down: {e}"
        );
        CliError::record_said(&e, said)
    })
}

/// Connect or disconnect the keyboard of the booted simulator `udid`, and
/// write down which: a key is a hardware key only on a keyboard set on
/// through smix.
pub(super) fn set(udid: &str, on: bool) -> Result<(), CliError> {
    let runtime = smix_simctl::devices::runtime_for_device(udid)?;
    if let Some(why) = refused_on(udid, runtime.as_deref()) {
        // the caller asked for what this kind of simulator does not take
        return Err(CliError::said(smix_error::Cause::Flow, why));
    }
    let machine = machine().map_err(CliError::host)?;
    // a sentence of the keyboard library's with nothing in it to tell
    // this Xcode, the device and CoreSimulator's own words apart
    smix_simctl::keyboard::set_hardware_keyboard(udid, on).map_err(CliError::Other)?;
    written_down(&machine, udid, on)
}

/// What reading the keyboard says beside its value.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct KeyboardRead {
    /// Why it is not among the settings read: unknown, which is not off.
    pub(crate) unread: Option<String>,
    /// What the device says that the value read does not.
    pub(crate) note: Option<String>,
    /// That the runner recorded for the device did not answer, so what
    /// the device reports was not read, whatever the value says.
    pub(crate) unanswered: Option<String>,
}

/// The setting as read: on where it was set on through smix and the device
/// reports a keyboard connected, off where it was not set through smix,
/// and unknown, with the reason, where the two disagree or one could not
/// be read.
pub(super) fn said(
    udid: &str,
    set: Result<bool, String>,
    device: Result<bool, String>,
) -> (Option<bool>, KeyboardRead) {
    let unknown = |unread: String| {
        let unread = Some(unread);
        (
            None,
            KeyboardRead {
                unread,
                ..Default::default()
            },
        )
    };
    let off = |note: Option<String>| {
        (
            Some(false),
            KeyboardRead {
                note,
                ..Default::default()
            },
        )
    };
    let again = format!("`smix sim settings --device {udid} hardware-keyboard=on`");
    match (set, device) {
        (Err(e), _) => unknown(format!(
            "whether hardware-keyboard was set on for {udid} through smix could not be read: {e}"
        )),
        (Ok(true), Ok(true)) => (Some(true), KeyboardRead::default()),
        (Ok(true), Ok(false)) => unknown(format!(
            "hardware-keyboard was set on for {udid} through smix and the device now reports \
             none connected; set it again with {again}"
        )),
        (Ok(true), Err(why)) => unknown(why),
        (Ok(false), Ok(false)) => off(None),
        (Ok(false), Ok(true)) => off(Some(format!(
            "the device reports a connected hardware keyboard that smix did not set; keys are \
             sent as with none connected until {again} sets it"
        ))),
        (Ok(false), Err(why)) => off(Some(format!(
            "it was not set on through smix, and what the device reports was not read: {why}"
        ))),
    }
}

/// What asking the device for its keyboard came to.
pub(super) enum Asked {
    /// No runner is recorded for the device.
    NoRunner,
    /// Whether one is recorded could not be looked up: why.
    Unrecorded(String),
    /// The runner recorded on this port, and its answer.
    Runner(u16, Result<Option<KeyboardState>, RunnerTransportError>),
}

/// The runner's own words for a state it could not read: the `saw` of its
/// `keyboard_state_unreadable` answer.
fn could_not_read(e: &RunnerTransportError) -> Option<String> {
    let RunnerTransportError::NonSuccessStatus { body, .. } = e else {
        return None;
    };
    let said: serde_json::Value = serde_json::from_str(body).ok()?;
    (said["error"] == "keyboard_state_unreadable")
        .then(|| said["saw"].as_str().map(str::to_owned))?
}

/// Whether a keyboard is connected to `udid`, or why that is not known:
/// unknown, which is not off.
pub(super) fn connected(udid: &str, asked: Asked) -> Result<bool, String> {
    match asked {
        Asked::NoRunner => Err(format!(
            "no runner is recorded for {udid}, and a connected keyboard is read through a \
             runner on the device (bring one up with `smix runner up --device {udid}` and read \
             it with `smix sim settings --device {udid}`)"
        )),
        Asked::Unrecorded(why) => Err(format!(
            "whether a runner is recorded for {udid} could not be looked up: {why}"
        )),
        Asked::Runner(_, Ok(Some(state))) => {
            Ok(state.hardware_keyboard == HardwareKeyboard::Connected)
        }
        Asked::Runner(port, Ok(None)) => Err(format!(
            "the runner recorded for {udid} on port {port} has no keyboard state to report: it \
             serves no /keyboard-state route, as an Apple TV's, an Apple Watch's and an Apple \
             Vision Pro's runner do not, nor a runner of another smix version"
        )),
        Asked::Runner(port, Err(e)) => match could_not_read(&e) {
            Some(saw) => Err(format!(
                "the runner on port {port} could not read the keyboard's state on the device: \
                 {saw}"
            )),
            None => Err(unanswered_on(port, &e).unwrap_or_else(|| {
                format!("the runner recorded for {udid} on port {port} answered with an error: {e}")
            })),
        },
    }
}

/// [`said`], from this machine's record and the runner recorded for `udid`.
pub(super) async fn read(udid: &str) -> (Option<bool>, KeyboardRead) {
    let asked = match crate::runner_target::recorded_runner_port(udid) {
        Ok(None) => Asked::NoRunner,
        Err(e) => Asked::Unrecorded(e.to_string()),
        Ok(Some(port)) => Asked::Runner(
            port,
            // whether a keyboard is connected needs no snapshot of the app
            HttpRunnerClient::new(port)
                .keyboard_state(Focus::Skip)
                .await,
        ),
    };
    let unanswered = match &asked {
        Asked::Runner(port, Err(e)) if could_not_read(e).is_none() => unanswered_on(*port, e),
        Asked::Runner(..) | Asked::NoRunner | Asked::Unrecorded(_) => None,
    };
    let set = machine().and_then(|machine| record::set_through_smix(&machine, udid));
    let (on, keyboard) = said(udid, set, connected(udid, asked));
    let keyboard = KeyboardRead {
        unanswered,
        ..keyboard
    };
    (on, keyboard)
}

/// The one sentence for a recorded runner that did not answer; `None` for
/// a runner that answered with an error.
fn unanswered_on(port: u16, e: &RunnerTransportError) -> Option<String> {
    smix_driver::no_runner_answered(e).then(|| {
        smix_runner_client::recorded_and_unanswered(
            port,
            "whether a hardware keyboard is connected",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_iphone_or_ipad_simulator_takes_a_keyboard() {
        let rt = |os: &str| format!("com.apple.CoreSimulator.SimRuntime.{os}-27-2");
        assert_eq!(refused_on("U", Some(&rt("iOS"))), None);
        let mut refused = 0;
        for (os, kind) in [
            ("watchOS", "an Apple Watch simulator"),
            ("tvOS", "an Apple TV simulator"),
            ("xrOS", "an Apple Vision Pro simulator"),
            ("carOS", "not an iPhone or iPad simulator"),
        ] {
            assert_eq!(
                refused_on("U", Some(&rt(os))),
                Some(format!(
                    "hardware-keyboard: U is {kind}; connecting a hardware keyboard is measured \
                     on iPhone and iPad simulators only, and smix sets it nowhere else"
                )),
                "{os}"
            );
            refused += 1;
        }
        assert_eq!(refused, 4);
        let unlisted = refused_on("U", None).expect("a device with no runtime is refused");
        assert!(
            unlisted.contains("not a simulator simctl lists"),
            "{unlisted}"
        );
    }

    #[test]
    fn it_is_the_one_setting_that_is_not_a_default() {
        let kept_out: Vec<Key> = Key::ALL
            .into_iter()
            .filter(|key| not_a_default(*key).is_some())
            .collect();
        assert_eq!(kept_out, [Key::HardwareKeyboard]);
    }

    fn state(keyboard: &str) -> KeyboardState {
        serde_json::from_value(serde_json::json!({
            "hardwareKeyboard": keyboard, "device": "simulator", "udid": "U",
            "focused": null, "focusRead": false,
        }))
        .expect("a keyboard state")
    }

    #[test]
    fn a_runner_that_answers_says_connected_or_not() {
        let answered = |keyboard| connected("U", Asked::Runner(22087, Ok(Some(state(keyboard)))));
        assert_eq!(answered("connected"), Ok(true));
        assert_eq!(answered("not-connected"), Ok(false));
    }

    /// A runner that does not answer: nothing listens on the port asked.
    async fn unanswered() -> (u16, RunnerTransportError) {
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            listener.local_addr().expect("addr").port()
        };
        let e = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
            .keyboard_state(Focus::Skip)
            .await
            .expect_err("nothing listens there");
        (port, e)
    }

    #[tokio::test]
    async fn each_way_the_keyboard_is_not_known_has_its_own_sentence() {
        let unknown = |asked| connected("U", asked).expect_err("unknown is not off");
        let no_runner = unknown(Asked::NoRunner);
        assert!(
            no_runner.starts_with("no runner is recorded for U, and a connected keyboard is read"),
            "{no_runner}"
        );
        assert!(
            no_runner.contains("`smix runner up --device U`"),
            "{no_runner}"
        );

        let (port, e) = unanswered().await;
        let no_answer = unknown(Asked::Runner(port, Err(e)));
        assert_eq!(
            no_answer,
            format!(
                "the runner recorded on port {port} did not answer, so whether a hardware \
                 keyboard is connected was not read"
            )
        );

        let no_route = unknown(Asked::Runner(22087, Ok(None)));
        assert!(
            no_route.starts_with(
                "the runner recorded for U on port 22087 has no keyboard state to report: it \
                 serves no /keyboard-state route"
            ),
            "{no_route}"
        );

        let unreadable = RunnerTransportError::NonSuccessStatus {
            endpoint: "/keyboard-state".into(),
            status: 500,
            body: r#"{"error":"keyboard_state_unreadable","ok":false,"saw":"no such symbol"}"#
                .into(),
        };
        let unreadable = unknown(Asked::Runner(22087, Err(unreadable)));
        assert_eq!(
            unreadable,
            "the runner on port 22087 could not read the keyboard's state on the device: no \
             such symbol"
        );

        let lookup = unknown(Asked::Unrecorded("the ledger is not json".into()));
        assert_eq!(
            lookup,
            "whether a runner is recorded for U could not be looked up: the ledger is not json"
        );

        let all = [no_runner, no_answer, no_route, unreadable, lookup];
        let distinct: std::collections::BTreeSet<&String> = all.iter().collect();
        assert_eq!(distinct.len(), 5);
    }

    /// Another 500 is the runner not answering the question, in its words.
    #[test]
    fn a_500_that_is_not_the_route_s_own_is_not_read_as_one() {
        let other = RunnerTransportError::NonSuccessStatus {
            endpoint: "/keyboard-state".into(),
            status: 500,
            body: r#"{"error":"request_context_lost","saw":"elsewhere"}"#.into(),
        };
        let said = connected("U", Asked::Runner(22087, Err(other))).expect_err("unknown");
        assert!(
            said.starts_with("the runner recorded for U on port 22087 answered with an error: "),
            "{said}"
        );
    }

    #[test]
    fn it_is_on_or_off_on_ios_and_refused_by_name_on_android() {
        use crate::settings_cmd::key::{Platform, Value};
        let key = Key::named("hardware-keyboard").expect("a setting of that name");
        assert_eq!(key, Key::HardwareKeyboard);
        assert_eq!(key.parse("on", Platform::Ios), Ok(Value::Bool(true)));
        assert_eq!(key.parse("off", Platform::Ios), Ok(Value::Bool(false)));
        assert!(key.parse("connected", Platform::Ios).is_err());
        assert_eq!(key.missing_on(Platform::Ios), None);
        assert_eq!(key.missing_on(Platform::Android), Some(NOT_ON_ANDROID));
    }

    #[test]
    fn a_change_that_no_runner_read_says_so_and_one_read_otherwise_says_what_it_read() {
        use crate::settings_cmd::key::Value;
        use crate::settings_cmd::read_back::missed_words;
        const BOUND: crate::outcome::looked::Ended = crate::outcome::looked::Ended::Bound;
        let on = Value::Bool(true);
        let why = connected("U", Asked::NoRunner).expect_err("unknown");
        let unread = KeyboardRead {
            unread: Some(why.clone()),
            ..Default::default()
        };
        let read = KeyboardRead::default();
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, None, &unread, BOUND),
            Some(format!(
                "hardware-keyboard was set to on and was not read back: {why}"
            ))
        );
        assert_eq!(
            missed_words(
                Key::HardwareKeyboard,
                &on,
                Some(&Value::Bool(false)),
                &read,
                BOUND
            ),
            Some(crate::outcome::looked::for_the_bound(
                "hardware-keyboard was set to on and reads off,"
            ))
        );
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, Some(&on), &read, BOUND),
            None
        );
        assert_eq!(
            missed_words(Key::BoldText, &on, None, &unread, BOUND),
            Some("bold-text was set to on and reads nothing".to_string())
        );
    }

    /// Off reads as off from the record alone, so a change to off is read
    /// back only when the device was read and agrees.
    #[test]
    fn off_is_read_back_only_when_the_device_was_read_and_agrees() {
        use crate::settings_cmd::key::Value;
        use crate::settings_cmd::read_back::missed_words;
        const BOUND: crate::outcome::looked::Ended = crate::outcome::looked::Ended::Bound;
        let off = Value::Bool(false);
        let after = |device| {
            let (on, keyboard) = said("U", Ok(false), device);
            missed_words(
                Key::HardwareKeyboard,
                &off,
                on.map(Value::Bool).as_ref(),
                &keyboard,
                BOUND,
            )
        };
        assert_eq!(after(Ok(false)), None);
        assert_eq!(
            after(Ok(true)),
            Some(
                "hardware-keyboard was set to off, and the device reports a connected hardware \
                 keyboard that smix did not set; keys are sent as with none connected until \
                 `smix sim settings --device U hardware-keyboard=on` sets it"
                    .to_string()
            )
        );
        assert_eq!(
            after(Err("no runner is recorded".into())),
            Some(
                "hardware-keyboard was set to off, and it was not set on through smix, and what \
                 the device reports was not read: no runner is recorded"
                    .to_string()
            )
        );
        // a note on the keyboard is no word on another setting
        let (_, noted) = said("U", Ok(false), Ok(true));
        assert_eq!(
            missed_words(Key::BoldText, &off, Some(&off), &noted, BOUND),
            None
        );
    }

    #[test]
    fn the_setting_reads_on_only_where_it_was_set_through_smix_and_the_device_agrees() {
        let none = KeyboardRead::default;
        let mut cells = 0;
        let mut cell = |set: Result<bool, String>, device: Result<bool, String>, want| {
            assert_eq!(
                said("U", set.clone(), device.clone()),
                want,
                "{set:?} {device:?}"
            );
            cells += 1;
        };
        let unknown = |why: &str| {
            let unread = Some(why.to_string());
            (
                None,
                KeyboardRead {
                    unread,
                    ..Default::default()
                },
            )
        };
        let off_noting = |note: &str| {
            let note = Some(note.to_string());
            (
                Some(false),
                KeyboardRead {
                    note,
                    ..Default::default()
                },
            )
        };
        let unread = || Err("no runner is recorded".to_string());
        cell(Ok(true), Ok(true), (Some(true), none()));
        cell(
            Ok(true),
            Ok(false),
            unknown(
                "hardware-keyboard was set on for U through smix and the device now reports \
                 none connected; set it again with `smix sim settings --device U \
                 hardware-keyboard=on`",
            ),
        );
        cell(Ok(true), unread(), unknown("no runner is recorded"));
        cell(Ok(false), Ok(false), (Some(false), none()));
        cell(
            Ok(false),
            Ok(true),
            off_noting(
                "the device reports a connected hardware keyboard that smix did not set; keys \
                 are sent as with none connected until `smix sim settings --device U \
                 hardware-keyboard=on` sets it",
            ),
        );
        cell(
            Ok(false),
            unread(),
            off_noting(
                "it was not set on through smix, and what the device reports was not read: no \
                 runner is recorded",
            ),
        );
        for device in [Ok(true), Ok(false), unread()] {
            cell(
                Err("the record is not json".into()),
                device,
                unknown(
                    "whether hardware-keyboard was set on for U through smix could not be \
                     read: the record is not json",
                ),
            );
        }
        assert_eq!(cells, 9);
    }

    #[test]
    fn a_keyboard_set_on_is_written_down_under_the_machine_directory_and_off_removes_it() {
        let machine = tempfile::tempdir().expect("a directory");
        let files = || {
            let mut found = Vec::new();
            let mut dirs = vec![machine.path().to_path_buf()];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(&dir).expect("a directory") {
                    let path = entry.expect("an entry").path();
                    if path.is_dir() {
                        dirs.push(path);
                    } else {
                        found.push(path);
                    }
                }
            }
            found
        };
        assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(false));
        written_down(machine.path(), "U-1", true).expect("written down");
        assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(true));
        assert_eq!(
            files(),
            [machine.path().join("hardware-keyboard").join("U-1")],
            "one record, under the machine directory"
        );
        written_down(machine.path(), "U-1", false).expect("forgotten");
        assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(false));
        assert_eq!(files(), Vec::<PathBuf>::new());
        written_down(machine.path(), "U-1", false).expect("off twice is off");

        let refused = written_down(machine.path(), "a/b", true).expect_err("not a device's id");
        assert_eq!(refused.whose(), smix_error::Cause::Flow);
        let said = refused.to_string();
        assert!(
            said.starts_with(
                "hardware-keyboard was set to on on a/b, and that could not be written down: "
            ),
            "{said}"
        );
    }
}
