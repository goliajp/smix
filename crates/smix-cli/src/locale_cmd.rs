//! `smix sim locale --device <device> <tag>`: `smix sim settings --device <device>
//! language=… [region=…]` from one tag, with a reboot to make apps already
//! running on a simulator start with it.

use smix_simctl::SimctlClient;

use crate::not_for_this_kind::Typed;
use crate::settings_cmd::key::{Key, Platform, Value};
use crate::settings_cmd::miss::Miss;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct LocaleArgs {
    /// Which device, by UDID, emulator serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// BCP-47 tag (e.g. `en`, `en-US`, `ja`, `zh-Hans`); a region in it
    /// (`US`) sets the region too.
    pub lang: String,
    /// Shut a simulator down and boot it back up after writing the
    /// locale, so apps that were running start with it.
    #[arg(long)]
    pub reboot: bool,
}

/// The tag as the settings it stands for.
fn words(tag: &str) -> Vec<String> {
    let mut w = vec![format!("{}={tag}", Key::Language.name())];
    if let Some(r) = crate::settings_cmd::key::region(tag) {
        w.push(format!("{}={r}", Key::Region.name()));
    }
    w
}

pub async fn run(simctl: &SimctlClient, args: LocaleArgs) -> Result<(), crate::CliError> {
    // judged by the device's kind, which its record gives whether or not
    // it is running
    if args.reboot && crate::settings_cmd::platform_of(&args.device)? == Platform::Android {
        return Err(crate::CliError::not_for_this_kind(
            Typed::LocaleReboot,
            "--reboot is for simulators; an emulator's apps see a new locale as soon as it is set",
        ));
    }
    let (platform, id, asked) = crate::settings_cmd::asked(&args.device, &words(&args.lang))?;
    // the locale and the reboot change the whole device, so both hold its lease
    let kind = crate::device_kind_of(&args.device);
    crate::device_for::holding(kind, &id, set(simctl, &args, platform, &id, &asked)).await
}

async fn set(
    simctl: &SimctlClient,
    args: &LocaleArgs,
    platform: Platform,
    id: &str,
    asked: &[(Key, Value)],
) -> Result<(), crate::CliError> {
    let crate::settings_cmd::Applied {
        before,
        after: read,
        missed,
        looked,
        ..
    } = crate::settings_cmd::apply(simctl, platform, id, asked).await?;
    let shown = |k: Key| read.get(&k).map_or_else(|| "—".into(), Value::words);
    println!(
        "locale: {id} language {}, region {}",
        shown(Key::Language),
        shown(Key::Region)
    );
    let device = crate::outcome::Device {
        id: id.to_owned(),
        kind: crate::device_kind_of(&args.device),
    };
    if platform == Platform::Android {
        said(device, &before, &read, &missed).looked(looked).print();
        return Ok(());
    }
    // a booted simulator always reports its appearance
    let booted = read.contains_key(&Key::Appearance);
    match then(booted, args.reboot, missed.is_empty()) {
        Then::StartsWithIt => println!("  {id} is shut down and starts with it"),
        Then::Reboot => {
            simctl.shutdown(id).await?;
            simctl.boot(id).await?;
            println!("  rebooted, so every app starts with it");
        }
        Then::LeftAsRead => println!(
            "  not rebooted: the locale does not read as asked, and {id} is left as it was read"
        ),
        Then::SayHow => println!(
            "  note: an app reads its locale when it starts; restart the app, or pass \
             --reboot to restart the simulator"
        ),
    }
    said(device, &before, &read, &missed).looked(looked).print();
    Ok(())
}

type Settings = std::collections::BTreeMap<Key, Value>;

/// The result of writing a locale: the language and region read before
/// and after, and what of them does not read as asked.
fn said(
    device: crate::outcome::Device,
    before: &Settings,
    read: &Settings,
    missed: &[Miss],
) -> crate::outcome::Outcome {
    let locale = |read: &Settings| {
        let of = |k: Key| read.get(&k).map_or(serde_json::Value::Null, Value::json);
        crate::outcome::fields!({ "language": of(Key::Language), "region": of(Key::Region) })
    };
    crate::outcome::changes::SIM_LOCALE
        .done(
            Some(device),
            crate::settings_cmd::result::read_as_asked(read, missed),
        )
        .before(&locale(before))
        .after(&locale(read))
        .misses(missed)
}

/// What follows the write on a simulator.
#[derive(Debug, PartialEq, Eq)]
enum Then {
    /// Shut down: nothing runs that would have to start again.
    StartsWithIt,
    /// Reboot, as asked.
    Reboot,
    /// A reboot was asked for and the locale does not read as asked: the
    /// simulator stays as the read found it, so the result describes the
    /// state it is left in.
    LeftAsRead,
    /// Say how a running app comes to see it.
    SayHow,
}

fn then(booted: bool, reboot: bool, reads_as_asked: bool) -> Then {
    match (booted, reboot, reads_as_asked) {
        (false, _, _) => Then::StartsWithIt,
        (true, true, true) => Then::Reboot,
        (true, true, false) => Then::LeftAsRead,
        (true, false, _) => Then::SayHow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_driver::looked::Unverified;

    /// A language and a region each read or not, before and after, with
    /// nothing missed, something missed, and a miss that has no words.
    #[test]
    fn every_locale_ends_in_a_result_whatever_was_read_of_it() {
        use crate::outcome::held::{devices, held};
        let maps = || {
            let mut maps = Vec::new();
            for language in [None, Some("ja")] {
                for region in [None, Some("JP")] {
                    let read: Settings = [(Key::Language, language), (Key::Region, region)]
                        .into_iter()
                        .filter_map(|(k, v)| Some((k, Value::Text(v?.into()))))
                        .collect();
                    maps.push(read);
                }
            }
            maps
        };
        let misses = [
            vec![],
            vec![
                Miss::beside(Unverified::unread("language reads en")),
                Miss::beside(Unverified::unread("region reads US")),
            ],
            vec![Miss::beside(Unverified::unread(""))],
        ];
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for before in maps() {
                for read in maps() {
                    for missed in &misses {
                        let yes = missed.is_empty();
                        let at = format!("{device:?} {before:?} {read:?} {missed:?}");
                        let device = device.clone();
                        held("sim locale", yes, &at, || {
                            said(device, &before, &read, missed)
                        });
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
        assert_eq!(built, 4 * 4 * 4 * 3);
        assert_eq!(as_asked, 4 * 4 * 4);
    }

    #[test]
    fn a_locale_that_does_not_read_as_asked_is_not_rebooted_over() {
        assert_eq!(then(true, true, false), Then::LeftAsRead);
        assert_eq!(then(true, true, true), Then::Reboot);
        assert_eq!(then(true, false, false), Then::SayHow);
        assert_eq!(then(true, false, true), Then::SayHow);
        assert_eq!(then(false, true, true), Then::StartsWithIt);
        assert_eq!(then(false, true, false), Then::StartsWithIt);
    }

    #[test]
    fn a_tag_with_a_region_sets_both() {
        assert_eq!(words("ja-JP"), ["language=ja-JP", "region=JP"]);
        assert_eq!(words("zh-Hans"), ["language=zh-Hans"]);
    }

    /// The change as `sim locale` prints it.
    #[test]
    fn sim_locale_reads_the_same_other_value_at_its_last_two_looks() {
        use crate::outcome::looked::Ended;
        use crate::settings_cmd::read_back::{Look, miss_of};
        let (want, read) = (Value::Text("ja".into()), Value::Text("en".into()));
        let keyboard = crate::settings_cmd::hardware_keyboard::KeyboardRead::default();
        let look = Look {
            read: Some(&read),
            keyboard: &keyboard,
        };
        let miss = miss_of(Key::Language, &want, &look, Some(&look), Ended::Bound).expect("a miss");
        assert_eq!(
            miss.not().read(),
            Some(&smix_runner_wire::ReadValue::word("en"))
        );
        let after = Settings::from([(Key::Language, read.clone())]);
        let device = crate::outcome::held::devices().remove(0);
        let result = said(device, &Settings::new(), &after, &[miss]);
        let said = serde_json::to_value(&result).expect("a result serializes");
        assert_eq!(said["readOutcome"], "differs", "{said}");
        assert!(said.get("lastReads").is_none(), "{said}");
    }
}
