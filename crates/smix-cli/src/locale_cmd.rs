//! `smix sim locale --device <device> <tag>`: `smix sim settings --device <device>
//! language=… [region=…]` from one tag, with a reboot to make apps already
//! running on a simulator start with it.

use smix_simctl::SimctlClient;

use crate::settings_cmd::key::{Key, Platform, Value};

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
    let err = crate::CliError::Other;
    let (platform, id) = crate::settings_cmd::resolve(&args.device)?;
    if args.reboot && platform == Platform::Android {
        return Err(err(
            "--reboot is for simulators; an emulator's apps see a new locale as soon as it is set"
                .into(),
        ));
    }
    let asked = crate::settings_cmd::parse(&words(&args.lang), platform).map_err(err)?;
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
    let err = crate::CliError::Other;
    let crate::settings_cmd::Applied {
        before,
        after: read,
        missed,
    } = crate::settings_cmd::apply(simctl, platform, id, asked)
        .await
        .map_err(err)?;
    let shown = |k: Key| read.get(&k).map_or_else(|| "—".into(), Value::words);
    println!(
        "locale: {id} language {}, region {}",
        shown(Key::Language),
        shown(Key::Region)
    );
    let locale = |read: &std::collections::BTreeMap<Key, Value>| {
        let of = |k: Key| read.get(&k).map_or(serde_json::Value::Null, Value::json);
        crate::outcome::fields!({ "language": of(Key::Language), "region": of(Key::Region) })
    };
    let result = crate::outcome::changes::SIM_LOCALE
        .done(
            Some(crate::outcome::Device {
                id: id.to_owned(),
                kind: crate::device_kind_of(&args.device),
            }),
            crate::settings_cmd::result::read_as_asked(&missed),
        )
        .before(&locale(&before))
        .after(&locale(&read));
    if platform == Platform::Android {
        result.print();
        return Ok(());
    }
    // a booted simulator always reports its appearance
    if !read.contains_key(&Key::Appearance) {
        println!("  {id} is shut down and starts with it");
    } else if args.reboot {
        simctl.shutdown(id).await?;
        simctl.boot(id).await?;
        println!("  rebooted, so every app starts with it");
    } else {
        println!(
            "  note: an app reads its locale when it starts; restart the app, or pass \
             --reboot to restart the simulator"
        );
    }
    result.print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_with_a_region_sets_both() {
        assert_eq!(words("ja-JP"), ["language=ja-JP", "region=JP"]);
        assert_eq!(words("zh-Hans"), ["language=zh-Hans"]);
    }
}
