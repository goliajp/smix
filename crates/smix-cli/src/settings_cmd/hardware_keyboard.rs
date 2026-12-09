//! `hardware-keyboard`: whether an iPhone or iPad simulator has a hardware
//! keyboard connected. Set through CoreSimulator on the Mac, read through
//! a runner on the device: nothing outside the device reports it.

use smix_runner_client::{
    Focus, HardwareKeyboard, HttpRunnerClient, KeyboardState, RunnerTransportError,
};

use super::key::Key;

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

/// Connect or disconnect the keyboard of the booted simulator `udid`.
pub(super) fn set(udid: &str, on: bool) -> Result<(), String> {
    let runtime = smix_simctl::devices::runtime_for_device(udid).map_err(|e| e.to_string())?;
    if let Some(why) = refused_on(udid, runtime.as_deref()) {
        return Err(why);
    }
    smix_simctl::keyboard::set_hardware_keyboard(udid, on)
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
            None => Err(format!(
                "the runner recorded for {udid} on port {port} did not answer: {e}"
            )),
        },
    }
}

/// [`connected`], asked of the runner recorded for `udid`.
pub(super) async fn read(udid: &str) -> Result<bool, String> {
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
    connected(udid, asked)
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
        let transport = e.to_string();
        let no_answer = unknown(Asked::Runner(port, Err(e)));
        assert_eq!(
            no_answer,
            format!("the runner recorded for U on port {port} did not answer: {transport}")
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
            said.starts_with("the runner recorded for U on port 22087 did not answer: "),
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
        use crate::settings_cmd::missed_words;
        let on = Value::Bool(true);
        let why = connected("U", Asked::NoRunner).expect_err("unknown");
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, None, Some(&why)),
            format!("hardware-keyboard was set to on and was not read back: {why}")
        );
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, Some(&Value::Bool(false)), None),
            "hardware-keyboard was set to on and reads off"
        );
        assert_eq!(
            missed_words(Key::BoldText, &on, None, Some(&why)),
            "bold-text was set to on and reads nothing"
        );
    }
}
