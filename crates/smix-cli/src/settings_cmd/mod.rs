//! `smix sim settings <device> [name=value …]`: read every user setting a
//! test may vary, or change some and read them all back.
//!
//! One table of settings ([`key::Key`]), each with what a platform does
//! with it or why it has none, so a setting a device cannot take is said
//! rather than skipped.

mod android;
mod app;
mod asked;
pub(crate) mod defaults;
mod device_keys;
mod hardware_keyboard;
mod ios;
pub(crate) mod key;
pub(crate) mod result;
mod tag;

use crate::outcome::looked;
use std::collections::BTreeMap;

use smix_simctl::SimctlClient;
use smix_simctl::registry::DeviceKind;

pub(crate) use asked::asked;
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

/// Every setting as read, and what reading the hardware keyboard says
/// beside its value: why it is not among them when it is not (unknown,
/// which is not off), and what the device reports otherwise.
pub(crate) async fn read(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
) -> Result<(BTreeMap<Key, Value>, hardware_keyboard::KeyboardRead), String> {
    match platform {
        Platform::Ios => {
            let mut read = ios::read(simctl, id).await?;
            let (on, keyboard) = hardware_keyboard::read(id).await;
            if let Some(on) = on {
                read.insert(Key::HardwareKeyboard, Value::Bool(on));
            }
            Ok((read, keyboard))
        }
        Platform::Android => Ok((android::read(id).await?, Default::default())),
    }
}

/// Every setting as read before and after a change, and each one asked
/// for that does not read as asked. With nothing asked the two reads are
/// the same one.
pub(crate) struct Applied {
    pub(crate) before: BTreeMap<Key, Value>,
    pub(crate) after: BTreeMap<Key, Value>,
    pub(crate) missed: Vec<String>,
    /// What reading the hardware keyboard said beside its value in `after`.
    pub(crate) keyboard: hardware_keyboard::KeyboardRead,
}

/// Make `asked` so on the device and read every setting back.
pub(crate) async fn apply(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
) -> Result<Applied, String> {
    let (now, keyboard) = read(simctl, platform, id).await?;
    if asked.is_empty() {
        return Ok(Applied {
            before: now.clone(),
            after: now,
            missed: Vec::new(),
            keyboard,
        });
    }
    match platform {
        Platform::Ios => ios::set(simctl, id, asked, &now).await?,
        Platform::Android => android::set(id, asked, &now).await?,
    }
    // a setting the device takes a moment to show is read until it shows;
    // one the device rounds comes to rest on another value, and two looks
    // in a row reading that value are the answer
    type Read = (BTreeMap<Key, Value>, hardware_keyboard::KeyboardRead);
    let agree = |a: Option<&Value>, b: Option<&Value>| match (a, b) {
        (Some(a), Some(b)) => a.agrees(b),
        (None, None) => true,
        (Some(_), None) | (None, Some(_)) => false,
    };
    let as_asked = |(after, _): &Read| {
        let reads_otherwise =
            |(k, want): &(Key, Value)| after.get(k).is_some_and(|got| !want.agrees(got));
        !asked.iter().any(reads_otherwise)
    };
    // only a setting that does not read as asked can still be on its way
    let as_before = |(after, _): &Read| {
        asked.iter().any(|(k, want)| {
            let got = after.get(k);
            !got.is_some_and(|got| want.agrees(got)) && agree(now.get(k), got)
        })
    };
    let same = |(a, _): &Read, (b, _): &Read| asked.iter().all(|(k, _)| agree(a.get(k), b.get(k)));
    let ((after, keyboard), ended) =
        looked::until_settled(|| read(simctl, platform, id), as_asked, as_before, same).await?;
    let missed = asked
        .iter()
        .filter_map(|(k, want)| missed_words(*k, want, after.get(k), &keyboard, ended))
        .collect();
    Ok(Applied {
        before: now,
        after,
        missed,
        keyboard,
    })
}

/// What a change says of a setting that does not read as asked, as the
/// looking `ended`; `None` where it does. The hardware keyboard reads as asked only when the
/// device was read and agrees: `keyboard` is what its read said besides.
fn missed_words(
    key: Key,
    want: &Value,
    read: Option<&Value>,
    keyboard: &hardware_keyboard::KeyboardRead,
    ended: looked::Ended,
) -> Option<String> {
    let asked = format!("{} was set to {}", key.name(), want.words());
    let (unread, note) = if key == Key::HardwareKeyboard {
        (keyboard.unread.as_deref(), keyboard.note.as_deref())
    } else {
        (None, None)
    };
    match (read, unread, note) {
        (Some(got), _, None) if want.agrees(got) => None,
        (Some(got), _, Some(note)) if want.agrees(got) => Some(format!("{asked}, and {note}")),
        (Some(_), _, Some(note)) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked}, and {note},"),
        )),
        (Some(got), _, None) => Some(looked::as_it_ended(
            ended,
            format_args!("{asked} and reads {},", got.words()),
        )),
        (None, Some(why), _) => Some(format!("{asked} and was not read back: {why}")),
        (None, None, _) => Some(format!("{asked} and reads nothing")),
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
    let (platform, id, asked) = asked(&device, &args.set)?;
    let Applied {
        before,
        after: read,
        mut missed,
        keyboard,
    } = applied(simctl, &device, platform, &id, &asked).await?;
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
        print(
            &acted_on,
            platform,
            &read,
            &keyboard,
            app.as_ref(),
            args.json,
        );
        return if missed.is_empty() {
            Ok(())
        } else {
            Err(err(format!("{id}: {}", missed.join("; "))))
        };
    }
    // the text is the same listing; with --json the result stands in for it
    print(&acted_on, platform, &read, &keyboard, app.as_ref(), false);
    result::changed(acted_on, &before, &read, app.as_ref(), &missed).print();
    Ok(())
}

fn print(
    device: &crate::outcome::Device,
    platform: Platform,
    read: &BTreeMap<Key, Value>,
    keyboard: &hardware_keyboard::KeyboardRead,
    app: Option<&serde_json::Value>,
    json: bool,
) {
    let id = device.id.as_str();
    if json {
        crate::outcome::print_read_compact(
            true,
            &result::read(device, platform, read, keyboard, app),
        );
        return;
    }
    println!("settings: {id} ({})", platform.name());
    for k in Key::ALL {
        let shown = match (read.get(&k), k.missing_on(platform), &keyboard.unread) {
            (Some(v), _, _) => v.words(),
            (None, Some(_), _) => format!("— (not on {})", platform.name()),
            (None, None, Some(why)) if k == Key::HardwareKeyboard => {
                format!("— (unknown: {why})")
            }
            (None, None, _) => "— (could not be read)".into(),
        };
        println!("  {:<28} {shown}", k.name());
    }
    if let Some(note) = &keyboard.note {
        println!("  note: {}: {note}", Key::HardwareKeyboard.name());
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
