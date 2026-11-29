//! `smix sim accessibility <device> [--<switch> on|off …] [--text-size …]`:
//! read, or change and read back, the accessibility settings apps on a
//! simulator or emulator see.

use std::time::{Duration, Instant};

use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct AccessibilityArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    pub device: String,
    /// The screen reader: VoiceOver as apps read it on a simulator (the
    /// simulator itself does not run VoiceOver), TalkBack on an emulator.
    #[arg(long, value_parser = on_off)]
    pub screen_reader: Option<bool>,
    /// Switch Control as apps read it on a simulator; Switch Access on an emulator.
    #[arg(long, value_parser = on_off)]
    pub switch_control: Option<bool>,
    /// Reduce Motion on a simulator; "Remove animations" (the three animator
    /// scales at 0) on an emulator.
    #[arg(long, value_parser = on_off)]
    pub reduce_motion: Option<bool>,
    /// Reduce Transparency. Simulators only: Android has no such setting.
    #[arg(long, value_parser = on_off)]
    pub reduce_transparency: Option<bool>,
    /// Bold Text.
    #[arg(long, value_parser = on_off)]
    pub bold_text: Option<bool>,
    /// Increase Contrast on a simulator; high-contrast text on an emulator.
    #[arg(long, value_parser = on_off)]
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

fn on_off(s: &str) -> Result<bool, String> {
    match s.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Ok(true),
        "off" | "false" | "no" => Ok(false),
        other => Err(format!("expected 'on' or 'off', got {other:?}")),
    }
}

/// One setting under one name on both platforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting {
    ScreenReader,
    SwitchControl,
    ReduceMotion,
    ReduceTransparency,
    BoldText,
    IncreaseContrast,
}

impl Setting {
    const ALL: [Setting; 6] = [
        Self::ScreenReader,
        Self::SwitchControl,
        Self::ReduceMotion,
        Self::ReduceTransparency,
        Self::BoldText,
        Self::IncreaseContrast,
    ];

    fn json_key(self) -> &'static str {
        match self {
            Self::ScreenReader => "screenReader",
            Self::SwitchControl => "switchControl",
            Self::ReduceMotion => "reduceMotion",
            Self::ReduceTransparency => "reduceTransparency",
            Self::BoldText => "boldText",
            Self::IncreaseContrast => "increaseContrast",
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::ScreenReader => "screen reader",
            Self::SwitchControl => "switch control",
            Self::ReduceMotion => "reduce motion",
            Self::ReduceTransparency => "reduce transparency",
            Self::BoldText => "bold text",
            Self::IncreaseContrast => "increase contrast",
        }
    }

    /// Whether apps on a simulator read it as on while nothing on the
    /// simulator does it: a simulator runs no VoiceOver and no Switch Control.
    fn read_but_not_run_on_a_simulator(self) -> bool {
        match self {
            Self::ScreenReader | Self::SwitchControl => true,
            Self::ReduceMotion
            | Self::ReduceTransparency
            | Self::BoldText
            | Self::IncreaseContrast => false,
        }
    }

    fn ios(self) -> smix_simctl::accessibility::Switch {
        use smix_simctl::accessibility::Switch as S;
        match self {
            Self::ScreenReader => S::ScreenReader,
            Self::SwitchControl => S::SwitchControl,
            Self::ReduceMotion => S::ReduceMotion,
            Self::ReduceTransparency => S::ReduceTransparency,
            Self::BoldText => S::BoldText,
            Self::IncreaseContrast => S::IncreaseContrast,
        }
    }

    fn android(self) -> Option<smix_adb::accessibility::Switch> {
        use smix_adb::accessibility::Switch as S;
        match self {
            Self::ScreenReader => Some(S::ScreenReader),
            Self::SwitchControl => Some(S::SwitchControl),
            Self::ReduceMotion => Some(S::ReduceMotion),
            Self::ReduceTransparency => None,
            Self::BoldText => Some(S::BoldText),
            Self::IncreaseContrast => Some(S::IncreaseContrast),
        }
    }
}

impl AccessibilityArgs {
    fn asked(&self) -> Vec<(Setting, bool)> {
        [
            (Setting::ScreenReader, self.screen_reader),
            (Setting::SwitchControl, self.switch_control),
            (Setting::ReduceMotion, self.reduce_motion),
            (Setting::ReduceTransparency, self.reduce_transparency),
            (Setting::BoldText, self.bold_text),
            (Setting::IncreaseContrast, self.increase_contrast),
        ]
        .into_iter()
        .filter_map(|(s, v)| v.map(|v| (s, v)))
        .collect()
    }
}

/// The settings as read, one platform's way.
struct Read {
    platform: &'static str,
    values: Vec<(Setting, Option<bool>)>,
    text_size: serde_json::Value,
}

pub async fn run(simctl: &SimctlClient, args: AccessibilityArgs) -> Result<(), crate::CliError> {
    let err = |m: String| crate::CliError::Other(m);
    let asked = args.asked();
    let (id, read) = if crate::device_kind_of(&args.device) == DeviceKind::Emulator {
        let serial = crate::resolve_android_serial(&args.device)?;
        if asked.iter().any(|(s, _)| s.android().is_none()) {
            return Err(err(
                "reduce transparency is an iOS setting; Android has nothing that \
                 corresponds to it"
                    .into(),
            ));
        }
        let scale = args
            .text_size
            .as_deref()
            .map(|t| {
                t.parse::<f64>()
                    .ok()
                    .filter(|s| (0.85..=2.0).contains(s))
                    .ok_or_else(|| {
                        err(format!(
                            "an emulator's text size is a font scale from 0.85 to 2.0, not {t:?}"
                        ))
                    })
            })
            .transpose()?;
        apply_android(&serial, &asked, scale).await.map_err(err)?;
        let read = read_android(&serial).await.map_err(err)?;
        (serial, read)
    } else {
        let udid = crate::resolve_device(&args.device)?;
        if let Some(t) = &args.text_size
            && !smix_simctl::accessibility::TEXT_SIZES.contains(&t.as_str())
        {
            return Err(err(format!(
                "a simulator's text size is one of {}, not {t:?}",
                smix_simctl::accessibility::TEXT_SIZES.join(", ")
            )));
        }
        for (s, on) in &asked {
            simctl.set_accessibility(&udid, s.ios(), *on).await?;
        }
        if let Some(t) = &args.text_size {
            simctl.set_text_size(&udid, t).await?;
        }
        let state = simctl.accessibility(&udid).await?;
        let values = Setting::ALL
            .iter()
            .map(|s| {
                let on = state
                    .switches
                    .iter()
                    .find(|(w, _)| *w == s.ios())
                    .map(|(_, on)| *on);
                (*s, on)
            })
            .collect();
        let read = Read {
            platform: "ios",
            values,
            text_size: state.text_size.into(),
        };
        (udid, read)
    };
    // what an app on the device reads, when smix has a runner there to ask
    let app = match crate::host::host().recorded_runner_port(&id) {
        Some(port) => smix_runner_client::HttpRunnerClient::new(port)
            .accessibility()
            .await
            .ok(),
        None => None,
    };
    // read back: every setting asked for reads as asked
    let mut missed: Vec<String> = asked
        .iter()
        .filter(|(s, on)| {
            read.values
                .iter()
                .find(|(r, _)| r == s)
                .and_then(|(_, v)| *v)
                != Some(*on)
        })
        .map(|(s, on)| {
            format!(
                "{} was set {} and reads otherwise",
                s.words(),
                if *on { "on" } else { "off" }
            )
        })
        .collect();
    if let Some(app) = &app {
        missed.extend(app_disagrees(&read, app));
    }
    print(&id, &read, app.as_ref(), args.json);
    if missed.is_empty() {
        Ok(())
    } else {
        Err(err(format!("{id}: {}", missed.join("; "))))
    }
}

/// The accessibility switches `asked` names, made so on `serial` the way
/// this command makes them: a service the image lacks is refused, and
/// TalkBack is waited for until apps read it.
pub(crate) async fn apply_android_switches(
    serial: &str,
    asked: &[(crate::settings_cmd::key::Key, bool)],
) -> Result<(), String> {
    use crate::settings_cmd::key::Key;
    let mapped: Vec<(Setting, bool)> = asked
        .iter()
        .filter_map(|(k, on)| {
            let s = match k {
                Key::ScreenReader => Setting::ScreenReader,
                Key::SwitchControl => Setting::SwitchControl,
                Key::ReduceMotion => Setting::ReduceMotion,
                Key::BoldText => Setting::BoldText,
                Key::IncreaseContrast => Setting::IncreaseContrast,
                _ => return None,
            };
            Some((s, *on))
        })
        .collect();
    apply_android(serial, &mapped, None).await
}

async fn apply_android(
    serial: &str,
    asked: &[(Setting, bool)],
    scale: Option<f64>,
) -> Result<(), String> {
    let adb = smix_adb::AdbClient::new();
    for (s, on) in asked {
        let sw = s.android().expect("refused above");
        if *on && let Some(service) = sw.service() {
            let there = adb
                .has_service(serial, service)
                .await
                .map_err(|e| e.to_string())?;
            if !there {
                return Err(format!(
                    "{serial}'s system image has no {} ({service}); an image with Google \
                     Play, or one that includes it, has",
                    s.words()
                ));
            }
        }
        adb.set_accessibility(serial, sw, *on)
            .await
            .map_err(|e| e.to_string())?;
        if *s == Setting::ScreenReader {
            touch_exploration_follows(&adb, serial, *on).await?;
        }
    }
    if let Some(scale) = scale {
        adb.set_text_scale(serial, scale)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// TalkBack turns touch exploration on once it has started: what apps ask
/// (`isTouchExplorationEnabled`). Measured on an API 36 emulator, within a
/// second of the setting.
async fn touch_exploration_follows(
    adb: &smix_adb::AdbClient,
    serial: &str,
    on: bool,
) -> Result<(), String> {
    let want = if on { "1" } else { "0" };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let looked = Instant::now();
        let now = adb
            .shell(
                serial,
                &["settings", "get", "secure", "touch_exploration_enabled"],
            )
            .await
            .map_err(|e| e.to_string())?;
        if now.trim() == want {
            return Ok(());
        }
        if looked >= deadline {
            return Err(format!(
                "TalkBack was turned {} and touch exploration still reads {} after 5 s",
                if on { "on" } else { "off" },
                now.trim()
            ));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn read_android(serial: &str) -> Result<Read, String> {
    let state = smix_adb::AdbClient::new()
        .accessibility(serial)
        .await
        .map_err(|e| e.to_string())?;
    let values = Setting::ALL
        .iter()
        .map(|s| {
            let on = s.android().and_then(|a| {
                state
                    .switches
                    .iter()
                    .find(|(w, _)| *w == a)
                    .map(|(_, on)| *on)
            });
            (*s, on)
        })
        .collect();
    Ok(Read {
        platform: "android",
        values,
        text_size: state.text_scale.into(),
    })
}

/// Where what an app reads differs from the settings: the app's runner
/// answers in its platform's own names.
fn app_disagrees(read: &Read, app: &serde_json::Value) -> Vec<String> {
    let setting = |s: Setting| {
        read.values
            .iter()
            .find(|(r, _)| *r == s)
            .and_then(|(_, v)| *v)
    };
    let pairs: Vec<(Setting, Option<bool>)> = if read.platform == "ios" {
        Setting::ALL
            .iter()
            .map(|s| {
                (
                    *s,
                    app.get(s.json_key()).and_then(serde_json::Value::as_bool),
                )
            })
            .collect()
    } else {
        vec![(
            Setting::ScreenReader,
            app.get("touchExploration")
                .and_then(serde_json::Value::as_bool),
        )]
    };
    pairs
        .into_iter()
        .filter_map(|(s, app_reads)| {
            let (want, got) = (setting(s)?, app_reads?);
            (want != got).then(|| {
                format!(
                    "{} is {} and an app reads it {}",
                    s.words(),
                    if want { "on" } else { "off" },
                    if got { "on" } else { "off" }
                )
            })
        })
        .collect()
}

fn print(id: &str, read: &Read, app: Option<&serde_json::Value>, json: bool) {
    if json {
        let mut o = serde_json::Map::new();
        o.insert("device".into(), id.into());
        o.insert("platform".into(), read.platform.into());
        for (s, v) in &read.values {
            o.insert(
                s.json_key().into(),
                v.map_or(serde_json::Value::Null, Into::into),
            );
        }
        o.insert("textSize".into(), read.text_size.clone());
        o.insert(
            "app".into(),
            app.cloned().unwrap_or(serde_json::Value::Null),
        );
        println!("{}", serde_json::Value::Object(o));
        return;
    }
    println!("accessibility: {id} ({})", read.platform);
    for (s, v) in &read.values {
        let word = match v {
            Some(true) => "on",
            Some(false) => "off",
            None => "— (not on this platform)",
        };
        println!("  {:<20} {word}", s.words());
    }
    let size = read
        .text_size
        .as_str()
        .map_or_else(|| read.text_size.to_string(), str::to_owned);
    println!("  {:<20} {size}", "text size");
    match app {
        Some(app) => println!("  as an app reads it: {app}"),
        None => println!("  (no smix runner on the device to ask what an app reads)"),
    }
    if read.platform == "ios"
        && read
            .values
            .iter()
            .any(|(s, v)| s.read_but_not_run_on_a_simulator() && *v == Some(true))
    {
        println!(
            "  note: apps read the screen reader / switch control as running; a simulator \
             runs neither, so nothing speaks or scans"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(platform: &'static str, screen_reader: bool, reduce_motion: bool) -> Read {
        Read {
            platform,
            values: Setting::ALL
                .iter()
                .map(|s| {
                    let v = match s {
                        Setting::ScreenReader => Some(screen_reader),
                        Setting::ReduceMotion => Some(reduce_motion),
                        Setting::ReduceTransparency if platform == "android" => None,
                        _ => Some(false),
                    };
                    (*s, v)
                })
                .collect(),
            text_size: serde_json::Value::Null,
        }
    }

    #[test]
    fn on_and_off_are_read_in_their_usual_spellings() {
        assert_eq!(on_off("ON"), Ok(true));
        assert_eq!(on_off("no"), Ok(false));
        assert!(on_off("maybe").is_err());
    }

    #[test]
    fn an_app_that_reads_a_setting_otherwise_is_said() {
        let app = serde_json::json!({"screenReader": false, "reduceMotion": true});
        let said = app_disagrees(&read("ios", true, true), &app);
        assert_eq!(said, ["screen reader is on and an app reads it off"]);
        assert!(app_disagrees(&read("ios", false, true), &app).is_empty());
    }

    #[test]
    fn on_android_an_app_is_asked_only_about_touch_exploration() {
        let app = serde_json::json!({"touchExploration": true});
        assert!(app_disagrees(&read("android", true, false), &app).is_empty());
        assert_eq!(
            app_disagrees(&read("android", false, true), &app),
            ["screen reader is off and an app reads it on"]
        );
    }
}
