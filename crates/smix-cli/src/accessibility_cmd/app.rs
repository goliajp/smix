//! What an app reads of the accessibility switches, as the device's runner
//! answers, beside what the settings say.

use std::collections::BTreeMap;

use super::{SWITCHES, camel, on, words};
use crate::outcome::looked::{self, AtDeadline};
use crate::settings_cmd::key::{Key, Platform, Value};
use crate::settings_cmd::miss::Miss;
use serde_json::json;
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;

/// What an app reads, as the runner recorded on `port` answered. A runner
/// that did not answer leaves the command its own outcome: the second
/// value is the sentence for what was not read. One that answered with an
/// error, or took the request and never answered, is a miss whose read
/// failed, with the transport's cause.
pub(super) fn asked_of_the_runner(
    port: u16,
    answer: Result<serde_json::Value, smix_runner_client::RunnerTransportError>,
    missed: &mut Vec<Miss>,
) -> (Option<serde_json::Value>, Option<String>) {
    match answer {
        Ok(app) => (Some(app), None),
        Err(e) if smix_driver::no_runner_answered(&e) => (
            None,
            Some(smix_runner_client::recorded_and_unanswered(
                port,
                "what an app reads",
            )),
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
            (None, None)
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

impl AppDisagreement {
    /// The disagreement in a listing, which looks once: both values, and
    /// which is which.
    pub(super) fn read_once(&self) -> Miss {
        Miss::beside(Unverified::differs(
            Cause::Device,
            self.value(self.app),
            format!(
                "{}: the system setting reads {}; an app is told {}",
                words(self.key),
                on(self.setting),
                on(self.app)
            ),
        ))
    }

    /// The disagreement after a change the app was watched for, `previous`
    /// being what it read of this switch at the look before the last. Each
    /// switch is held by its own two looks: one still changing says nothing
    /// of another.
    fn at_the_deadline(&self, previous: Option<bool>) -> Miss {
        let not = Unverified::at_the_deadline(
            (&self.app, previous.as_ref()),
            Cause::Device,
            |app| self.value(*app),
            |at| {
                looked::for_the_bound(match at {
                    AtDeadline::Same | AtDeadline::OneLook => self.words(),
                    AtDeadline::Changed(older) => format!(
                        "{} is {} and an app reads it {}",
                        words(self.key),
                        on(self.setting),
                        looked::at_two_looks(on(*older), on(self.app))
                    ),
                })
            },
            |a, b| a == b,
        );
        Miss::of(self.key, &Value::Bool(self.setting), not)
    }

    fn value(&self, app: bool) -> ReadValue {
        ReadValue::of(json!({
            "switch": self.key.name(), "setting": self.setting, "app": app,
        }))
    }
}

/// The name an app's runner gives a switch, in its platform's own terms;
/// `None` where the runner says nothing of it.
fn field(platform: Platform, key: Key) -> Option<String> {
    match platform {
        Platform::Ios => SWITCHES.contains(&key).then(|| camel(key.name())),
        Platform::Android => (key == Key::ScreenReader).then(|| "touchExploration".into()),
    }
}

/// What an app reads of one switch.
fn app_reads(platform: Platform, app: &serde_json::Value, key: Key) -> Option<bool> {
    app.get(field(platform, key)?)?.as_bool()
}

/// What an app did not read as the settings have it after a change it was
/// watched for, from its last answer and the one before.
pub(super) fn missed_by_the_app(
    (platform, read): (Platform, &BTreeMap<Key, Value>),
    app: &serde_json::Value,
    previous: Option<&serde_json::Value>,
) -> Vec<Miss> {
    app_disagrees(platform, read, app)
        .into_iter()
        .map(|miss| {
            miss.at_the_deadline(previous.and_then(|app| app_reads(platform, app, miss.key)))
        })
        .collect()
}

/// Where what an app reads differs from the settings.
pub(super) fn app_disagrees(
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    app: &serde_json::Value,
) -> Vec<AppDisagreement> {
    SWITCHES
        .iter()
        .copied()
        .filter_map(|k| {
            let got = app_reads(platform, app, k)?;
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

#[cfg(test)]
mod tests;
