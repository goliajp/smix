//! `smix sim settings <device> [name=value …]`: read every user setting a
//! test may vary, or change some and read them all back.
//!
//! One table of settings ([`key::Key`]), each with what a platform does
//! with it or why it has none, so a setting a device cannot take is said
//! rather than skipped.

mod android;
pub(crate) mod defaults;
mod device_keys;
mod ios;
pub(crate) mod key;
mod tag;

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;

use key::{Key, Platform, Value};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct SettingsArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    pub device: Option<String>,
    /// Settings to change, as `name=value` (`language=en region=US
    /// window-animation-scale=0`); `--list` names them all. None: read.
    pub set: Vec<String>,
    /// Also say what this app sees: a language it set for itself overrides
    /// the device's.
    #[arg(long)]
    pub app: Option<String>,
    /// Stop and launch `--app` again after the change, so it starts with
    /// the new settings (an iOS app reads its language when it starts).
    #[arg(long, requires = "app")]
    pub relaunch: bool,
    /// This machine's defaults instead of a device's: `name=value …` every
    /// `smix sim boot` here applies, none to read them, `name=` to drop one.
    #[arg(long, conflicts_with_all = ["app", "relaunch"])]
    pub default: bool,
    /// Every setting, the values it takes, and what each platform does.
    #[arg(long)]
    pub list: bool,
    /// The settings as JSON.
    #[arg(long)]
    pub json: bool,
}

pub(crate) fn platform_of(device: &str) -> Result<Platform, crate::CliError> {
    match crate::device_kind_of(device) {
        DeviceKind::Simulator => Ok(Platform::Ios),
        DeviceKind::Emulator => Ok(Platform::Android),
        DeviceKind::PhysicalIos | DeviceKind::PhysicalAndroid => {
            Err(crate::CliError::Other(format!(
                "{device} is a physical device; its settings are its owner's, and smix changes them \
             only on simulators and emulators"
            )))
        }
    }
}

/// `name=value` words as settings for `platform`, refused by name.
pub(crate) fn parse(words: &[String], platform: Platform) -> Result<Vec<(Key, Value)>, String> {
    words
        .iter()
        .map(|w| {
            let (name, value) = w
                .split_once('=')
                .ok_or_else(|| format!("{w:?}: expected name=value"))?;
            let key = Key::named(name).ok_or_else(|| {
                format!(
                    "no setting named {name:?}; there are {}",
                    Key::ALL.map(Key::name).join(", ")
                )
            })?;
            if let Some(why) = key.missing_on(platform) {
                return Err(format!("{name} on {}: {why}", platform.name()));
            }
            Ok((key, key.parse(value, platform)?))
        })
        .collect()
}

pub(crate) async fn read(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
) -> Result<BTreeMap<Key, Value>, String> {
    match platform {
        Platform::Ios => ios::read(simctl, id).await,
        Platform::Android => android::read(id).await,
    }
}

/// Make `asked` so on the device and read every setting back.
pub(crate) async fn apply(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
) -> Result<(BTreeMap<Key, Value>, Vec<String>), String> {
    let now = read(simctl, platform, id).await?;
    if asked.is_empty() {
        return Ok((now, Vec::new()));
    }
    match platform {
        Platform::Ios => ios::set(simctl, id, asked, &now).await?,
        Platform::Android => android::set(id, asked, &now).await?,
    }
    let after = read(simctl, platform, id).await?;
    let missed = asked
        .iter()
        .filter(|(k, want)| !after.get(k).is_some_and(|got| want.agrees(got)))
        .map(|(k, want)| {
            format!(
                "{} was set to {} and reads {}",
                k.name(),
                want.words(),
                after.get(k).map_or_else(|| "nothing".into(), Value::words)
            )
        })
        .collect();
    Ok((after, missed))
}

pub(crate) async fn run(
    simctl: &SimctlClient,
    mut args: SettingsArgs,
) -> Result<(), crate::CliError> {
    let err = crate::CliError::Other;
    if args.list {
        list();
        return Ok(());
    }
    if args.default {
        // with no device, every word is a setting
        args.set.splice(0..0, args.device.take());
        return defaults::run(&args.set, args.json).map_err(err);
    }
    let device = args
        .device
        .ok_or_else(|| err("name a device, or pass --default or --list".into()))?;
    let platform = platform_of(&device)?;
    let id = match platform {
        Platform::Android => crate::resolve_android_serial(&device)?,
        Platform::Ios => crate::resolve_device(&device)?,
    };
    let asked = parse(&args.set, platform).map_err(err)?;
    let (read, mut missed) = apply(simctl, platform, &id, &asked).await.map_err(err)?;
    let app = match &args.app {
        Some(app) => Some(
            app_view(simctl, platform, &id, app, &read, &asked, &mut missed)
                .await
                .map_err(err)?,
        ),
        None => None,
    };
    if args.relaunch
        && let Some(app) = &args.app
    {
        relaunch(simctl, platform, &device, &id, app).await?;
    }
    print(&id, platform, &read, app.as_ref(), args.json);
    if missed.is_empty() {
        Ok(())
    } else {
        Err(err(format!("{id}: {}", missed.join("; "))))
    }
}

/// What `app` sees of the language: its own, when it set one, or the
/// device's. An app that overrides the language a test asked for is a
/// mismatch.
async fn app_view(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    app: &str,
    read: &BTreeMap<Key, Value>,
    asked: &[(Key, Value)],
    missed: &mut Vec<String>,
) -> Result<serde_json::Value, String> {
    let own = match platform {
        Platform::Ios => simctl
            .app_languages(id, app)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .next(),
        Platform::Android => {
            let l = smix_adb::AdbClient::new()
                .app_locales(id, app)
                .await
                .map_err(|e| e.to_string())?;
            l.split(',')
                .map(str::trim)
                .find(|s| !s.is_empty())
                .map(str::to_owned)
        }
    };
    let device = read.get(&Key::Language).cloned();
    let sees = own.as_deref().and_then(key::language).or(device);
    if let (Some(own), Some((_, want))) = (&own, asked.iter().find(|(k, _)| *k == Key::Language))
        && !sees.as_ref().is_some_and(|s| want.agrees(s))
    {
        missed.push(format!(
            "{app} sets its own language ({own}), so it does not see {}",
            want.words()
        ));
    }
    Ok(serde_json::json!({
        "id": app,
        "ownLanguage": own,
        "language": sees.map(|v| v.json()),
    }))
}

async fn relaunch(
    simctl: &SimctlClient,
    platform: Platform,
    device: &str,
    id: &str,
    app: &str,
) -> Result<(), crate::CliError> {
    match platform {
        Platform::Ios => {
            let _ = simctl.terminate(id, app).await;
        }
        Platform::Android => {
            smix_adb::AdbClient::new()
                .force_stop(id, app)
                .await
                .map_err(|e| crate::CliError::Other(e.to_string()))?;
        }
    }
    crate::sim_launch::run(simctl, device, app, &[], &[]).await
}

fn print(
    id: &str,
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    app: Option<&serde_json::Value>,
    json: bool,
) {
    if json {
        let settings: serde_json::Map<String, serde_json::Value> = read
            .iter()
            .map(|(k, v)| (k.name().to_owned(), v.json()))
            .collect();
        let missing: serde_json::Map<String, serde_json::Value> = Key::ALL
            .iter()
            .filter_map(|k| {
                k.missing_on(platform)
                    .map(|why| (k.name().to_owned(), why.into()))
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "device": id,
                "platform": platform.name(),
                "settings": settings,
                "notOnThisPlatform": missing,
                "app": app,
            })
        );
        return;
    }
    println!("settings: {id} ({})", platform.name());
    for k in Key::ALL {
        let shown = match (read.get(&k), k.missing_on(platform)) {
            (Some(v), _) => v.words(),
            (None, Some(_)) => format!("— (not on {})", platform.name()),
            (None, None) => "— (could not be read)".into(),
        };
        println!("  {:<28} {shown}", k.name());
    }
    if let Some(app) = app {
        println!(
            "  as {} sees it: {app}",
            app["id"].as_str().unwrap_or("the app")
        );
    }
    if platform == Platform::Ios {
        println!(
            "  note: an app reads its language and region when it starts; one already \
             running keeps what it started with (--app <id> --relaunch restarts it)"
        );
    }
}

fn list() {
    for k in Key::ALL {
        let on = |p: Platform| {
            k.missing_on(p)
                .map_or_else(|| "yes".to_owned(), |why| format!("no — {why}"))
        };
        println!(
            "{}\n    ios: {}\n    android: {}",
            k.name(),
            on(Platform::Ios),
            on(Platform::Android)
        );
    }
}
