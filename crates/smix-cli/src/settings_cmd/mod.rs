//! `smix sim settings <device> [name=value …]`: read every user setting a
//! test may vary, or change some and read them all back.
//!
//! One table of settings ([`key::Key`]), each with what a platform does
//! with it or why it has none, so a setting a device cannot take is said
//! rather than skipped.

mod android;
mod app;
pub(crate) mod defaults;
mod device_keys;
mod hardware_keyboard;
mod ios;
pub(crate) mod key;
pub(crate) mod result;
mod tag;

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;

use key::{Key, Platform, Value};

/// Whether the first word is a device where 26 took one: 27 names the
/// device with `--device`, and every setting is written `name=value`.
pub(crate) fn device_given_as_a_setting(args: &SettingsArgs) -> bool {
    args.device.is_none() && !args.default && args.set.first().is_some_and(|s| !s.contains('='))
}

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct SettingsArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    #[arg(long)]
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
    #[arg(long, conflicts_with_all = ["app", "relaunch", "device"])]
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

/// The device's platform and the id its tools take: a UDID, or an
/// emulator's serial.
pub(crate) fn resolve(device: &str) -> Result<(Platform, String), crate::CliError> {
    let platform = platform_of(device)?;
    let id = match platform {
        Platform::Android => crate::resolve_android_serial(device)?,
        Platform::Ios => crate::resolve_device(device)?,
    };
    Ok((platform, id))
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

/// Every setting as read, and why the hardware keyboard is not among them
/// when it is not: unknown, which is not off.
pub(crate) async fn read(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
) -> Result<(BTreeMap<Key, Value>, Option<String>), String> {
    match platform {
        Platform::Ios => {
            let mut read = ios::read(simctl, id).await?;
            let unread = match hardware_keyboard::read(id).await {
                Ok(connected) => {
                    read.insert(Key::HardwareKeyboard, Value::Bool(connected));
                    None
                }
                Err(why) => Some(why),
            };
            Ok((read, unread))
        }
        Platform::Android => Ok((android::read(id).await?, None)),
    }
}

/// Every setting as read before and after a change, and each one asked
/// for that does not read as asked. With nothing asked the two reads are
/// the same one.
pub(crate) struct Applied {
    pub(crate) before: BTreeMap<Key, Value>,
    pub(crate) after: BTreeMap<Key, Value>,
    pub(crate) missed: Vec<String>,
    /// Why the hardware keyboard is not in `after`, when it is not.
    pub(crate) keyboard_unread: Option<String>,
}

/// Make `asked` so on the device and read every setting back.
pub(crate) async fn apply(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
) -> Result<Applied, String> {
    let (now, keyboard_unread) = read(simctl, platform, id).await?;
    if asked.is_empty() {
        return Ok(Applied {
            before: now.clone(),
            after: now,
            missed: Vec::new(),
            keyboard_unread,
        });
    }
    match platform {
        Platform::Ios => ios::set(simctl, id, asked, &now).await?,
        Platform::Android => android::set(id, asked, &now).await?,
    }
    let (after, keyboard_unread) = read(simctl, platform, id).await?;
    let missed = asked
        .iter()
        .filter(|(k, want)| !after.get(k).is_some_and(|got| want.agrees(got)))
        .map(|(k, want)| missed_words(*k, want, after.get(k), keyboard_unread.as_deref()))
        .collect();
    Ok(Applied {
        before: now,
        after,
        missed,
        keyboard_unread,
    })
}

/// What a change says of a setting that does not read as asked.
/// `keyboard_unread` is why the hardware keyboard could not be read.
fn missed_words(
    key: Key,
    want: &Value,
    read: Option<&Value>,
    keyboard_unread: Option<&str>,
) -> String {
    let asked = format!("{} was set to {}", key.name(), want.words());
    match (read, keyboard_unread) {
        (Some(got), _) => format!("{asked} and reads {}", got.words()),
        (None, Some(why)) if key == Key::HardwareKeyboard => {
            format!("{asked} and was not read back: {why}")
        }
        (None, _) => format!("{asked} and reads nothing"),
    }
}

/// [`apply`], holding the device's lease when anything is changed: a
/// setting is the whole device's, under every app on it. Only reading
/// takes no lease.
pub(crate) async fn applied(
    simctl: &SimctlClient,
    device: &str,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
) -> Result<Applied, crate::CliError> {
    let work = async {
        apply(simctl, platform, id, asked)
            .await
            .map_err(crate::CliError::Other)
    };
    if asked.is_empty() {
        return work.await;
    }
    crate::device_for::holding(crate::device_kind_of(device), id, work).await
}

pub(crate) async fn run(simctl: &SimctlClient, args: SettingsArgs) -> Result<(), crate::CliError> {
    let err = crate::CliError::Other;
    if args.list {
        list();
        return Ok(());
    }
    if args.default {
        return defaults::run(&args.set, args.json).map_err(err);
    }
    let device = args
        .device
        .ok_or_else(|| err("name a device with --device, or pass --default or --list".into()))?;
    let (platform, id) = resolve(&device)?;
    let asked = parse(&args.set, platform).map_err(err)?;
    let Applied {
        before,
        after: read,
        mut missed,
        keyboard_unread,
    } = applied(simctl, &device, platform, &id, &asked).await?;
    let unread = keyboard_unread.as_deref();
    let app = match &args.app {
        Some(app) => Some(
            app::app_view(simctl, platform, &id, app, &read, &asked, &mut missed)
                .await
                .map_err(err)?,
        ),
        None => None,
    };
    if args.relaunch
        && let Some(app) = &args.app
    {
        app::relaunch(simctl, platform, &device, &id, app).await?;
    }
    let acted_on = crate::outcome::Device {
        id: id.clone(),
        kind: crate::device_kind_of(&device),
    };
    if asked.is_empty() {
        print(&acted_on, platform, &read, unread, app.as_ref(), args.json);
        return if missed.is_empty() {
            Ok(())
        } else {
            Err(err(format!("{id}: {}", missed.join("; "))))
        };
    }
    // the text is the same listing; with --json the result stands in for it
    print(&acted_on, platform, &read, unread, app.as_ref(), false);
    result::changed(acted_on, &before, &read, app.as_ref(), &missed).print();
    Ok(())
}

fn print(
    device: &crate::outcome::Device,
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    keyboard_unread: Option<&str>,
    app: Option<&serde_json::Value>,
    json: bool,
) {
    let id = device.id.as_str();
    if json {
        crate::outcome::print_read_compact(
            true,
            &result::read(device, platform, read, keyboard_unread, app),
        );
        return;
    }
    println!("settings: {id} ({})", platform.name());
    for k in Key::ALL {
        let shown = match (read.get(&k), k.missing_on(platform), keyboard_unread) {
            (Some(v), _, _) => v.words(),
            (None, Some(_), _) => format!("— (not on {})", platform.name()),
            (None, None, Some(why)) if k == Key::HardwareKeyboard => {
                format!("— (unknown: {why})")
            }
            (None, None, _) => "— (could not be read)".into(),
        };
        println!("  {:<28} {shown}", k.name());
    }
    if let Some(app) = app {
        println!(
            "  as {} sees it: {app}",
            app["id"].as_str().unwrap_or("the app")
        );
    }
    // a booted simulator always reports its appearance; one shut down has
    // only its preferences file to read
    if platform == Platform::Ios && !read.contains_key(&Key::Appearance) {
        println!(
            "  note: the simulator is shut down; only its language and region are read and \
             written until it boots"
        );
    } else if platform == Platform::Ios {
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
