//! What an app reads of the accessibility switches, as the device's runner
//! answers, beside what the settings say.

use std::collections::BTreeMap;

use super::{SWITCHES, camel, on, words};
use crate::settings_cmd::key::{Key, Platform, Value};
use crate::settings_cmd::miss::Miss;

/// What an app reads, as the runner recorded on `port` answered. A runner
/// that did not answer leaves the command its own outcome: the second
/// value is the sentence for what was not read. One that answered with an
/// error, or took the request and never answered, is a miss, and the third
/// value is whose it is.
pub(super) fn asked_of_the_runner(
    port: u16,
    answer: Result<serde_json::Value, smix_runner_client::RunnerTransportError>,
    missed: &mut Vec<Miss>,
) -> (
    Option<serde_json::Value>,
    Option<String>,
    Option<smix_error::Cause>,
) {
    match answer {
        Ok(app) => (Some(app), None, None),
        Err(e) if smix_driver::no_runner_answered(&e) => (
            None,
            Some(smix_runner_client::recorded_and_unanswered(
                port,
                "what an app reads",
            )),
            None,
        ),
        Err(e) => {
            let cause = smix_driver::transport_cause(&e);
            let words = match e.did_not_answer() {
                Some(within) => format!(
                    "the runner on port {port} {within}, so what an app reads was not checked; {}",
                    smix_runner_client::NO_ANSWER_NEXT
                ),
                None => format!(
                    "the runner on port {port} answered with an error ({e}), so what an app reads \
                     was not checked"
                ),
            };
            missed.push(Miss::read_failed(cause, words));
            (None, None, Some(cause))
        }
    }
}

pub(super) struct AppDisagreement {
    pub(super) key: Key,
    pub(super) setting: bool,
    pub(super) app: bool,
}

impl AppDisagreement {
    pub(super) fn words(&self) -> String {
        format!(
            "{} is {} and an app reads it {}",
            words(self.key),
            on(self.setting),
            on(self.app)
        )
    }
}

/// Where what an app reads differs from the settings: the app's runner
/// answers in its platform's own names.
pub(super) fn app_disagrees(
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    app: &serde_json::Value,
) -> Vec<AppDisagreement> {
    let asked: Vec<(Key, String)> = match platform {
        Platform::Ios => SWITCHES.iter().map(|k| (*k, camel(k.name()))).collect(),
        Platform::Android => vec![(Key::ScreenReader, "touchExploration".into())],
    };
    asked
        .into_iter()
        .filter_map(|(k, field)| {
            let got = app.get(&field)?.as_bool()?;
            let Value::Bool(want) = read.get(&k)? else {
                return None;
            };
            (*want != got).then_some(AppDisagreement {
                key: k,
                setting: *want,
                app: got,
            })
        })
        .collect()
}
