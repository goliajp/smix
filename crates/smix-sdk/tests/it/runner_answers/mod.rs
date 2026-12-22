//! What the runner of each system answers each route: one file a system.
//! A route a file does not name is one that runner does not serve.

use crate::a_fill_returns_what_the_field_read::email_on_screen;
use crate::plain_runner::{Answer, Asked, runner};
use serde_json::Value;
use smix_driver::{AndroidDriver, Driver, HostKeys, KeyboardRecord, SimctlDriver};
use smix_sdk::HttpRunnerClient;
use smix_sdk::device_control::DeviceOs;
use std::sync::{Arc, Mutex};

fn file(os: DeviceOs) -> Option<&'static str> {
    match os {
        DeviceOs::Ios => Some(include_str!("ios.json")),
        DeviceOs::Android => Some(include_str!("android.json")),
        DeviceOs::Tvos => Some(include_str!("tvos.json")),
        DeviceOs::Watchos => Some(include_str!("watchos.json")),
        // nothing about its verbs is established
        DeviceOs::Visionos => None,
    }
}

/// Each route the runner on `os` serves and its answer.
pub fn answers(os: DeviceOs) -> Option<serde_json::Map<String, Value>> {
    let said: Value = serde_json::from_str(file(os)?).expect("json");
    let Value::Object(answers) = said["answers"].clone() else {
        panic!("{}: no answers", os.name());
    };
    Some(answers)
}

/// Host key presses, written down instead of sent.
#[derive(Default)]
pub struct Pressed(pub Mutex<Vec<String>>);

#[async_trait::async_trait]
impl HostKeys for Pressed {
    async fn press(&self, _udid: &str, chord: &smix_simctl::keyboard::Chord) -> Result<(), String> {
        let chord = chord.as_str().to_string();
        self.0.lock().expect("keys").push(chord);
        Ok(())
    }
}

/// A machine where every simulator's keyboard was set on through smix.
struct EverySet;

impl KeyboardRecord for EverySet {
    fn set_through_smix(&self, _udid: &str) -> Result<bool, String> {
        Ok(true)
    }

    fn any_set(&self) -> Result<bool, String> {
        Ok(true)
    }
}

/// The driver of a device running `os`, its runner's log and the keys its
/// host was asked to press; `None` where nothing is known of its runner.
pub fn device(os: DeviceOs) -> Option<(Box<dyn Driver>, Asked, Arc<Pressed>)> {
    let answers = answers(os)?;
    let [tree, _] = email_on_screen();
    let mut paths: Vec<(&str, Answer)> = answers
        .iter()
        .map(|(route, said)| (route.as_str(), Answer::new("200 OK", said.to_string())))
        .collect();
    paths.push(tree);
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let keys = Arc::new(Pressed::default());
    let driver: Box<dyn Driver> = match os {
        DeviceOs::Android => Box::new(AndroidDriver::new(client)),
        DeviceOs::Ios | DeviceOs::Tvos | DeviceOs::Watchos | DeviceOs::Visionos => Box::new(
            SimctlDriver::new(client)
                .with_host_keys(Arc::clone(&keys) as Arc<dyn HostKeys>)
                .with_keyboard_record(Arc::new(EverySet)),
        ),
    };
    Some((driver, asked, keys))
}
