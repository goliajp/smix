//! A key press on an iPhone or iPad is sent by the keyboard state the
//! runner reports: with a hardware keyboard connected to a simulator the
//! host presses the key and the runner's `/press-key` is not asked; without
//! one the software keyboard's keys go to the runner and the others are
//! refused, naming the setting that connects a keyboard.

use std::sync::{Arc, Mutex};

use smix_driver::key_route::{KeyAsked, SentAs};
use smix_driver::{AfterKey, Driver, HostKeys, HttpRunnerClient, KeyboardRecord, SimctlDriver};
use smix_input::KeyName;
use smix_simctl::keyboard::Chord;

use crate::plain_runner::{Answer, Asked};

pub(crate) const UDID: &str = "0A000000-0000-4000-8000-0000000005C1";

/// Host key presses written down instead of sent.
#[derive(Default)]
pub(crate) struct Pressed {
    keys: Mutex<Vec<(String, String)>>,
    pub(crate) fails: Option<&'static str>,
}

#[async_trait::async_trait]
impl HostKeys for Pressed {
    async fn press(&self, udid: &str, chord: &Chord) -> Result<(), String> {
        self.keys
            .lock()
            .expect("keys")
            .push((udid.to_string(), chord.as_str().to_string()));
        match self.fails {
            Some(why) => Err(why.to_string()),
            None => Ok(()),
        }
    }
}

impl Pressed {
    pub(crate) fn keys(&self) -> Vec<(String, String)> {
        self.keys.lock().expect("keys").clone()
    }
}

/// What the record says of every simulator: whether its keyboard was set on
/// through smix, or why that could not be read.
pub(crate) struct Recorded(pub(crate) Result<bool, &'static str>);

impl KeyboardRecord for Recorded {
    fn set_through_smix(&self, _udid: &str) -> Result<bool, String> {
        self.0.map_err(str::to_string)
    }

    // a machine where some simulator is on record: every key asks
    fn any_set(&self) -> Result<bool, String> {
        Ok(true)
    }
}

/// A machine where no keyboard was ever set on through smix.
pub(crate) struct NoneSet;

impl KeyboardRecord for NoneSet {
    fn set_through_smix(&self, _udid: &str) -> Result<bool, String> {
        Ok(false)
    }

    fn any_set(&self) -> Result<bool, String> {
        Ok(false)
    }
}

pub(crate) fn state(keyboard: &str, device: &str, focused: Option<&str>) -> Answer {
    let udid = match device {
        "simulator" => serde_json::json!(UDID),
        _ => serde_json::Value::Null,
    };
    let focused =
        focused.map(|id| serde_json::json!({"identifier": id, "label": id, "role": "button"}));
    Answer::new(
        "200 OK",
        serde_json::json!({
            "ok": true, "hardwareKeyboard": keyboard, "device": device, "udid": udid,
            "focused": focused, "focusRead": true,
        })
        .to_string(),
    )
}

pub(crate) fn pressed_ok() -> Answer {
    Answer::new("200 OK", r#"{"ok":true}"#)
}

/// [`device_recorded`] where the keyboard was set on through smix.
pub(crate) fn device(states: &[Answer], host: Pressed) -> (SimctlDriver, Asked, Arc<Pressed>) {
    device_recorded(states, host, Recorded(Ok(true)))
}

/// [`device_recorded`] where no keyboard was set on through smix.
pub(crate) fn device_unset(
    states: &[Answer],
    host: Pressed,
) -> (SimctlDriver, Asked, Arc<Pressed>) {
    device_recorded(states, host, Recorded(Ok(false)))
}

/// A runner answering `/keyboard-state` with `states` in turn and
/// `/press-key` with ok, a driver on it reading `record`, and what the host
/// was asked to press.
pub(crate) fn device_recorded(
    states: &[Answer],
    host: Pressed,
    record: Recorded,
) -> (SimctlDriver, Asked, Arc<Pressed>) {
    let mut paths: Vec<(&str, Answer)> = states
        .iter()
        .map(|s| ("/keyboard-state", s.clone()))
        .collect();
    paths.push(("/press-key", pressed_ok()));
    paths.push(("/back", pressed_ok()));
    let (port, asked) = crate::plain_runner::runner(&paths, Answer::new("404 Not Found", ""));
    let host = Arc::new(host);
    let driver = SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
    .with_host_keys(Arc::clone(&host) as Arc<dyn HostKeys>)
    .with_keyboard_record(Arc::new(record));
    (driver, asked, host)
}

pub(crate) fn no_keys() -> Vec<(String, String)> {
    Vec::new()
}

pub(crate) fn key(name: KeyName) -> KeyAsked {
    KeyAsked::Key(name)
}

#[tokio::test]
async fn a_connected_keyboard_s_key_is_pressed_by_the_host_and_focus_is_read_twice() {
    let (driver, asked, host) = device(
        &[
            state("connected", "simulator", Some("hk_one")),
            state("connected", "simulator", Some("hk_two")),
        ],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "tab".to_string())]);
    assert_eq!(
        asked.methods(),
        ["GET /keyboard-state", "GET /keyboard-state"],
        "the runner is asked for the state before and after, and for no key"
    );
    assert_eq!(pressed.sent_as, SentAs::HardwareKey);
    let focused = |s: Option<&smix_runner_client::KeyboardState>| {
        s.and_then(|s| s.focused.as_ref())
            .map(|f| f.identifier.clone())
    };
    assert_eq!(focused(pressed.before.as_ref()).as_deref(), Some("hk_one"));
    assert_eq!(focused(pressed.after_state()).as_deref(), Some("hk_two"));
}

#[tokio::test]
async fn the_trait_s_press_reads_the_state_once_and_presses_every_keyboard_key_from_the_host() {
    let mut checked = 0;
    for name in KeyName::ALL {
        let Some(chord) = Chord::of_key(name) else {
            continue;
        };
        let (driver, asked, host) =
            device(&[state("connected", "simulator", None)], Pressed::default());
        Driver::press_key(&driver, name).await.expect("pressed");
        assert_eq!(
            host.keys(),
            [(UDID.to_string(), chord.as_str().to_string())],
            "{name}"
        );
        assert_eq!(asked.methods(), ["GET /keyboard-state"], "{name}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}

#[tokio::test]
async fn without_a_keyboard_tab_is_refused_naming_the_setting_and_nothing_is_pressed() {
    let (driver, asked, host) = device_unset(
        &[state("not-connected", "simulator", None)],
        Pressed::default(),
    );
    let failure = Driver::press_key(&driver, KeyName::Tab)
        .await
        .expect_err("the software keyboard has no tab");
    assert_eq!(
        failure.message,
        format!(
            "pressing tab: this simulator has no hardware keyboard connected, and the software \
             keyboard has no tab key. Connect one with `smix sim settings --device {UDID} \
             hardware-keyboard=on` and press tab again."
        )
    );
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn without_a_keyboard_return_is_the_software_keyboard_s_key() {
    let (driver, asked, host) = device_unset(
        &[state("not-connected", "simulator", Some("field"))],
        Pressed::default(),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Return), "return")
        .await
        .expect("pressed");
    assert_eq!(pressed.sent_as, SentAs::SoftwareKeyboard);
    assert_eq!(host.keys(), no_keys());
    // the focus read stays where it was, so it is read again for the bound
    assert_eq!(
        asked.methods()[..3],
        [
            "GET /keyboard-state",
            "POST /press-key",
            "GET /keyboard-state"
        ]
    );
    let requests = asked.lock().expect("log");
    assert_eq!(requests[1].1["key"], "return");
}

#[tokio::test]
async fn a_physical_device_is_told_it_is_one() {
    for keyboard in ["connected", "not-connected"] {
        let (driver, asked, host) =
            device(&[state(keyboard, "physical", None)], Pressed::default());
        let failure = Driver::press_key(&driver, KeyName::Escape)
            .await
            .expect_err("no escape on a phone's software keyboard");
        assert!(
            failure
                .message
                .starts_with("pressing escape: this is a physical iPhone or iPad,"),
            "{}",
            failure.message
        );
        assert_eq!(host.keys(), no_keys());
        assert_eq!(asked.methods(), ["GET /keyboard-state"]);
    }
}

#[tokio::test]
async fn a_device_button_asks_for_no_keyboard_state() {
    let mut checked = 0;
    for name in KeyName::ALL {
        if Chord::of_key(name).is_some() {
            continue;
        }
        let (driver, asked, host) =
            device(&[state("connected", "simulator", None)], Pressed::default());
        let pressed = driver
            .press_key_saying(&key(name), &name.to_string())
            .await
            .expect("pressed");
        assert_eq!(pressed.sent_as, SentAs::DeviceButton, "{name}");
        assert_eq!(
            (pressed.before, pressed.after),
            (None, AfterKey::NotAsked),
            "{name}"
        );
        // the client sends back to the route the back verb has
        let route = if name == KeyName::Back {
            "POST /back"
        } else {
            "POST /press-key"
        };
        assert_eq!(asked.methods(), [route], "{name}");
        assert_eq!(host.keys(), no_keys());
        checked += 1;
    }
    assert_eq!(checked, 5);
}

#[tokio::test]
async fn a_runner_without_the_route_presses_as_before_and_is_asked_once() {
    let (driver, asked, host) = device(&[Answer::new("404 Not Found", "")], Pressed::default());
    let pressed = driver
        .press_key_saying(&key(KeyName::ArrowDown), "down")
        .await
        .expect("an Apple TV's remote");
    assert_eq!(pressed.sent_as, SentAs::RunnerKey);
    assert_eq!((pressed.before, pressed.after), (None, AfterKey::NotAsked));
    Driver::press_key(&driver, KeyName::ArrowUp)
        .await
        .expect("pressed");
    assert_eq!(
        asked.methods(),
        ["GET /keyboard-state", "POST /press-key", "POST /press-key"],
        "which routes a runner serves is asked once"
    );
    assert_eq!(host.keys(), no_keys());
}

#[tokio::test]
async fn a_combination_is_pressed_by_the_host_or_refused_naming_the_setting() {
    let combo = "shift+tab".parse().expect("a combination");
    let (driver, asked, host) =
        device(&[state("connected", "simulator", None)], Pressed::default());
    driver.press_key_combo(&combo).await.expect("pressed");
    assert_eq!(host.keys(), [(UDID.to_string(), "shift+tab".to_string())]);
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);

    let (driver, asked, host) = device_unset(
        &[state("not-connected", "simulator", None)],
        Pressed::default(),
    );
    let failure = driver
        .press_key_combo(&combo)
        .await
        .expect_err("no combination without a keyboard");
    assert!(
        failure.message.contains(&format!(
            "`smix sim settings --device {UDID} hardware-keyboard=on`"
        )),
        "{}",
        failure.message
    );
    assert!(
        failure.message.starts_with("pressing shift+tab: "),
        "{}",
        failure.message
    );
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn a_key_the_host_could_not_press_says_why() {
    let (driver, asked, _host) = device(
        &[state("connected", "simulator", None)],
        Pressed {
            fails: Some("SimulatorKit gave no keyboard"),
            ..Pressed::default()
        },
    );
    let failure = driver
        .press_key_saying(&key(KeyName::Tab), "tab")
        .await
        .expect_err("the host press failed");
    assert_eq!(
        failure.message,
        format!("pressing tab on the hardware keyboard of {UDID}: SimulatorKit gave no keyboard")
    );
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}
