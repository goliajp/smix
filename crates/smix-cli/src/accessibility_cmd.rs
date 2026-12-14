//! `smix sim accessibility --device <device> [--<switch> on|off …] [--text-size …]`:
//! the accessibility rows of `smix sim settings`, read and changed the same
//! way, with what an app on the device reads beside them.

use std::collections::BTreeMap;

use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;

use crate::outcome::looked;
use crate::settings_cmd::key::{Key, Platform, Value};
use crate::settings_cmd::miss::{self, Miss};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct AccessibilityArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// The screen reader: VoiceOver as apps read it on a simulator (the
    /// simulator itself does not run VoiceOver), TalkBack on an emulator.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub screen_reader: Option<bool>,
    /// Switch Control as apps read it on a simulator; Switch Access on an emulator.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub switch_control: Option<bool>,
    /// Reduce Motion on a simulator; "Remove animations" (the three animator
    /// scales at 0) on an emulator.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub reduce_motion: Option<bool>,
    /// Reduce Transparency. Simulators only: Android has no such setting.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub reduce_transparency: Option<bool>,
    /// Bold Text.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub bold_text: Option<bool>,
    /// Increase Contrast on a simulator; high-contrast text on an emulator.
    #[arg(long, value_parser = crate::parse_on_off)]
    pub increase_contrast: Option<bool>,
    /// Text size: on a simulator a size `simctl ui content_size` names
    /// (`large` is the default, up to `accessibility-extra-extra-extra-large`);
    /// on an emulator a font scale from 0.85 to 2.0 (1.0 is the default).
    #[arg(long)]
    pub text_size: Option<String>,
    /// The settings as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The switches this command shows, in its order.
const SWITCHES: [Key; 6] = [
    Key::ScreenReader,
    Key::SwitchControl,
    Key::ReduceMotion,
    Key::ReduceTransparency,
    Key::BoldText,
    Key::IncreaseContrast,
];

/// `screen-reader` as the JSON field `screenReader`.
fn camel(name: &str) -> String {
    let mut parts = name.split('-');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for p in parts {
        let mut c = p.chars();
        if let Some(first) = c.next() {
            out.extend(first.to_uppercase());
            out.push_str(c.as_str());
        }
    }
    out
}

fn words(k: Key) -> String {
    k.name().replace('-', " ")
}

fn on(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

impl AccessibilityArgs {
    /// The flags as `sim settings` words: `screen-reader=on`.
    fn settings_words(&self) -> Vec<String> {
        let flags = [
            self.screen_reader,
            self.switch_control,
            self.reduce_motion,
            self.reduce_transparency,
            self.bold_text,
            self.increase_contrast,
        ];
        let mut w: Vec<String> = SWITCHES
            .iter()
            .zip(flags)
            .filter_map(|(k, v)| v.map(|v| format!("{}={}", k.name(), on(v))))
            .collect();
        if let Some(t) = &self.text_size {
            w.push(format!("{}={t}", Key::TextSize.name()));
        }
        w
    }
}

pub async fn run(simctl: &SimctlClient, args: AccessibilityArgs) -> Result<(), crate::CliError> {
    let (platform, id, asked) = crate::settings_cmd::asked(&args.device, &args.settings_words())?;
    let crate::settings_cmd::Applied {
        before,
        after: read,
        mut missed,
        looked: settings_looked,
        ..
    } = crate::settings_cmd::applied(simctl, &args.device, platform, &id, &asked).await?;
    // what an app on the device reads, when smix has a runner there to ask
    // whose a miss of the runner's read is, when the read itself failed
    let mut runner_cause = None;
    let mut app_looked = None;
    let (app, unread) = match crate::runner_target::recorded_runner_port(&id)? {
        Some(port) => {
            let client = smix_runner_client::HttpRunnerClient::new(port);
            // an app is told of a changed switch a moment after the setting holds it
            let agrees = |app: &serde_json::Value| {
                asked.is_empty() || app_disagrees(platform, &read, app).is_empty()
            };
            let answer = looked::until(|| client.accessibility(), agrees).await;
            app_looked = answer.as_ref().ok().map(|answer| answer.took);
            let answer = answer.map(|answer| answer.read);
            let (app, unread, cause) = asked_of_the_runner(port, answer, &mut missed);
            runner_cause = cause;
            (app, unread)
        }
        None => (None, None),
    };
    if let Some(app) = &app {
        missed.extend(app_disagrees(platform, &read, app).into_iter().map(|miss| {
            if asked.is_empty() {
                Miss::beside(Unverified::differs(
                    Cause::Device,
                    ReadValue::of(serde_json::json!({"switch": miss.key.name(), "setting": miss.setting, "app": miss.app})),
                    miss.words(),
                ))
            } else {
                Miss::of(
                    miss.key,
                    &Value::Bool(miss.setting),
                    Unverified::differs(
                        Cause::Device,
                        ReadValue::of(serde_json::json!({"switch": miss.key.name(), "setting": miss.setting, "app": miss.app})),
                        looked::for_the_bound(miss.words()),
                    ),
                )
            }
        }));
    }
    let device = crate::outcome::Device {
        id: id.clone(),
        kind: crate::device_kind_of(&args.device),
    };
    let unread = unread.as_deref();
    if asked.is_empty() {
        if missed.is_empty() {
            print(&device, platform, &read, app.as_ref(), unread, args.json);
            return Ok(());
        }
        // a read that failed prints the failure alone with --json
        if !args.json {
            print(&device, platform, &read, app.as_ref(), unread, false);
        }
        return read_only_said(&id, &missed, runner_cause);
    }
    // the text is the same listing; with --json the result stands in for it
    print(&device, platform, &read, app.as_ref(), unread, false);
    // a change whose app view was not read is not read as asked
    missed.extend(unread.map(|why| Miss::beside(Unverified::unread(why))));
    // the two read backs, the settings' and the app's, are one command's
    let took = [settings_looked, app_looked]
        .into_iter()
        .flatten()
        .reduce(|a, b| a + b);
    said(device, &before, &read, app, &missed)
        .looked(took)
        .print();
    Ok(())
}

fn read_only_said(
    id: &str,
    missed: &[Miss],
    runner_cause: Option<Cause>,
) -> Result<(), crate::CliError> {
    if missed.is_empty() {
        return Ok(());
    }
    Err(crate::CliError::said(
        runner_cause.unwrap_or(Cause::Smix),
        format!("{id}: {}", miss::words(missed)),
    ))
}

/// What an app reads, as the runner recorded on `port` answered. A runner
/// that did not answer leaves the command its own outcome: the second
/// value is the sentence for what was not read. One that answered with an
/// error, or took the request and never answered, is a miss, and the third
/// value is whose it is.
fn asked_of_the_runner(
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

/// The result of changing switches: all of them as read before and
/// after, what an app reads beside the ones after, and what was missed.
fn said(
    device: crate::outcome::Device,
    before: &BTreeMap<Key, Value>,
    read: &BTreeMap<Key, Value>,
    app: Option<serde_json::Value>,
    missed: &[Miss],
) -> crate::outcome::Outcome {
    let mut now = switches(read);
    now.insert("app".into(), app.unwrap_or(serde_json::Value::Null));
    crate::outcome::changes::SIM_ACCESSIBILITY
        .done(
            Some(device),
            crate::settings_cmd::result::read_as_asked(read, missed),
        )
        .before(&switches(before))
        .after(&now)
}

/// The switches and the text size as the JSON fields this command prints.
fn switches(read: &BTreeMap<Key, Value>) -> serde_json::Map<String, serde_json::Value> {
    let shown = |k: Key| read.get(&k).map_or(serde_json::Value::Null, Value::json);
    let mut o: serde_json::Map<String, serde_json::Value> = SWITCHES
        .iter()
        .map(|k| (camel(k.name()), shown(*k)))
        .collect();
    o.insert("textSize".into(), shown(Key::TextSize));
    o
}

struct AppDisagreement {
    key: Key,
    setting: bool,
    app: bool,
}

impl AppDisagreement {
    fn words(&self) -> String {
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
fn app_disagrees(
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

fn print(
    device: &crate::outcome::Device,
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    app: Option<&serde_json::Value>,
    unread: Option<&str>,
    json: bool,
) {
    let id = device.id.as_str();
    if json {
        let mut o = crate::outcome::fields!({ "device": device, "platform": platform.name() });
        o.extend(switches(read));
        o.insert(
            "app".into(),
            app.cloned().unwrap_or(serde_json::Value::Null),
        );
        let not_read: serde_json::Map<_, _> = unread
            .iter()
            .map(|why| ("app".to_owned(), (*why).into()))
            .collect();
        o.insert("notRead".into(), not_read.into());
        crate::outcome::print_read_compact(true, &o);
        return;
    }
    println!("accessibility: {id} ({})", platform.name());
    let shown = |k: Key| match (read.get(&k), k.missing_on(platform)) {
        (Some(v), _) => v.words(),
        (None, Some(_)) => "— (not on this platform)".into(),
        (None, None) => "— (could not be read)".into(),
    };
    for k in SWITCHES {
        println!("  {:<20} {}", words(k), shown(k));
    }
    println!("  {:<20} {}", "text size", shown(Key::TextSize));
    match (app, unread) {
        (Some(app), _) => println!("  as an app reads it: {app}"),
        (None, Some(why)) => println!("  ({why})"),
        (None, None) => println!("  (no smix runner on the device to ask what an app reads)"),
    }
    let running = [Key::ScreenReader, Key::SwitchControl]
        .iter()
        .any(|k| read.get(k) == Some(&Value::Bool(true)));
    if platform == Platform::Ios && running {
        println!(
            "  note: apps read the screen reader / switch control as running; a simulator \
             runs neither, so nothing speaks or scans"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_failure_keeps_its_existing_cause_and_order() {
        assert!(read_only_said("U", &[], None).is_ok());
        let difference = Miss::beside(Unverified::differs(
            Cause::Device,
            ReadValue::of(
                serde_json::json!({"switch": "screen-reader", "setting": true, "app": false}),
            ),
            "screen reader is on and an app reads it off",
        ));
        let failed = Miss::read_failed(Cause::Host, "runner read failed");
        for (rows, runner_cause, cause, words) in [
            (
                vec![difference.clone()],
                None,
                Cause::Smix,
                "U: screen reader is on and an app reads it off",
            ),
            (
                vec![difference, failed],
                Some(Cause::Host),
                Cause::Host,
                "U: screen reader is on and an app reads it off; runner read failed",
            ),
        ] {
            let error = read_only_said("U", &rows, runner_cause).expect_err("the listing failed");
            let crate::CliError::Failed { said, failure } = error else {
                panic!("expected a named failure: {error:?}");
            };
            assert_eq!(failure.cause(), cause);
            assert_eq!(said, words);
        }
    }

    fn read(platform: Platform, screen_reader: bool, reduce_motion: bool) -> BTreeMap<Key, Value> {
        SWITCHES
            .iter()
            .filter(|k| k.missing_on(platform).is_none())
            .map(|k| {
                let v = match k {
                    Key::ScreenReader => screen_reader,
                    Key::ReduceMotion => reduce_motion,
                    _ => false,
                };
                (*k, Value::Bool(v))
            })
            .collect()
    }

    /// Each switch and the text size read on, off, or not at all, before
    /// and after, with each thing a runner answers about an app and each
    /// kind of miss.
    #[test]
    fn every_change_of_a_switch_ends_in_a_result_whatever_was_read() {
        use crate::outcome::held::{devices, held};
        let keys: Vec<Key> = SWITCHES.into_iter().chain([Key::TextSize]).collect();
        assert_eq!(keys.len(), 7);
        let maps = || {
            let mut maps = vec![BTreeMap::new()];
            for value in [Value::Bool(true), Value::Bool(false), Value::Default] {
                maps.push(keys.iter().map(|k| (*k, value.clone())).collect());
                for k in &keys {
                    maps.push(BTreeMap::from([(*k, value.clone())]));
                }
            }
            maps
        };
        let apps = [
            None,
            Some(serde_json::json!({ "screenReader": true })),
            Some(serde_json::json!("not an object")),
            Some(serde_json::Value::Null),
        ];
        let misses = [
            vec![],
            vec![Miss::beside(Unverified::unread(
                "bold text is on and an app reads it off",
            ))],
            vec![Miss::beside(Unverified::unread(""))],
        ];
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for read in maps() {
                for app in &apps {
                    for missed in &misses {
                        let yes = missed.is_empty();
                        let at = format!("{device:?} {read:?} {app:?} {missed:?}");
                        let device = device.clone();
                        held("sim accessibility", yes, &at, || {
                            said(device, &BTreeMap::new(), &read, app.clone(), missed)
                        });
                        let device = crate::outcome::held::devices().remove(0);
                        held("sim accessibility", yes, &at, || {
                            said(device, &read, &BTreeMap::new(), app.clone(), missed)
                        });
                        built += 2;
                        as_asked += 2 * usize::from(yes);
                    }
                }
            }
        }
        let read = 1 + 3 * (1 + keys.len());
        assert_eq!(built, 4 * read * apps.len() * misses.len() * 2);
        assert_eq!(as_asked, 4 * read * apps.len() * 2);
    }

    #[test]
    fn a_runner_that_did_not_answer_is_not_a_miss_and_one_that_refused_is() {
        use smix_runner_client::RunnerTransportError as E;
        let mut missed = Vec::new();
        let never = E::Unreachable {
            endpoint: "/accessibility".into(),
            message: format!("{} http://127.0.0.1:1", smix_runner_client::NEVER_ANSWERED),
        };
        let (app, unread, cause) = asked_of_the_runner(41987, Err(never), &mut missed);
        assert_eq!(app, None);
        assert_eq!(cause, None);
        assert_eq!(
            unread.as_deref(),
            Some(
                "the runner recorded on port 41987 could not be reached, so what an app reads was not read"
            )
        );
        assert!(missed.is_empty(), "{missed:?}");
        let refused = E::NonSuccessStatus {
            endpoint: "/accessibility".into(),
            status: 500,
            body: "refused".into(),
        };
        assert_eq!(
            asked_of_the_runner(41987, Err(refused), &mut missed),
            (None, None, Some(smix_error::Cause::Smix))
        );
        assert_eq!(missed.len(), 1);
        assert!(
            missed[0].why().contains("answered with an error"),
            "{missed:?}"
        );
        let silent = E::NoAnswerWithin {
            endpoint: "/accessibility".into(),
            tries: 2,
            each: std::time::Duration::from_millis(20_500),
        };
        // this side stopped waiting: the machine's, as every other surface
        // says of the same error
        assert_eq!(
            asked_of_the_runner(41987, Err(silent), &mut missed),
            (None, None, Some(smix_error::Cause::Host))
        );
        assert_eq!(
            missed[1].why(),
            "the runner on port 41987 took the /accessibility request and did not answer \
             within 41 s (2 tries of 20.5 s), so what an app reads was not checked; the runner \
             may be waiting on the app under test, for example on a main thread kept busy; look \
             at the screen (`smix sim screenshot --device <device> <out.png>`) and at the app's own log \
             before reading again"
        );
    }

    #[test]
    fn the_flags_become_the_settings_words_and_their_json_names() {
        let args = AccessibilityArgs {
            device: "d".into(),
            screen_reader: Some(true),
            switch_control: None,
            reduce_motion: Some(false),
            reduce_transparency: None,
            bold_text: None,
            increase_contrast: None,
            text_size: Some("1.3".into()),
            json: false,
        };
        assert_eq!(
            args.settings_words(),
            ["screen-reader=on", "reduce-motion=off", "text-size=1.3"]
        );
        assert_eq!(camel("reduce-transparency"), "reduceTransparency");
        assert_eq!(camel("bold-text"), "boldText");
    }

    #[test]
    fn an_app_that_reads_a_setting_otherwise_is_said() {
        let app = serde_json::json!({"screenReader": false, "reduceMotion": true});
        let said = app_disagrees(Platform::Ios, &read(Platform::Ios, true, true), &app);
        assert_eq!(
            said.iter().map(AppDisagreement::words).collect::<Vec<_>>(),
            ["screen reader is on and an app reads it off"]
        );
        assert!(app_disagrees(Platform::Ios, &read(Platform::Ios, false, true), &app).is_empty());
    }

    #[test]
    fn on_android_an_app_is_asked_only_about_touch_exploration() {
        let app = serde_json::json!({"touchExploration": true, "reduceMotion": false});
        let a = Platform::Android;
        assert!(app_disagrees(a, &read(a, true, true), &app).is_empty());
        assert_eq!(
            app_disagrees(a, &read(a, false, true), &app)
                .iter()
                .map(AppDisagreement::words)
                .collect::<Vec<_>>(),
            ["screen reader is off and an app reads it on"]
        );
    }
}
