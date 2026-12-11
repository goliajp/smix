//! What a settings command was asked, for the device it named.
//!
//! The words are read against the device's platform before the device is
//! looked for: a setting or a value the platform does not have is the
//! command line's mistake whether or not the device is running, and the
//! platform of a registered device is in its record.

use super::key::{Key, Platform, Value};
use crate::CliError;
use crate::not_for_this_kind::Typed;
use smix_error::Cause;

/// The settings asked for, as names and values.
pub(crate) type Settings = Vec<(Key, Value)>;

/// The device's platform, the id its tools take (a UDID, or an emulator's
/// serial) and `words` as its settings.
pub(crate) fn asked(
    device: &str,
    words: &[String],
) -> Result<(Platform, String, Settings), CliError> {
    let platform = super::platform_of(device)?;
    let asked = parse(words, platform)?;
    let id = match platform {
        Platform::Android => crate::resolve_android_serial(device)?,
        Platform::Ios => crate::resolve_device(device)?,
    };
    Ok((platform, id, asked))
}

fn other(platform: Platform) -> Platform {
    match platform {
        Platform::Ios => Platform::Android,
        Platform::Android => Platform::Ios,
    }
}

/// `name=value` words as settings for `platform`, refused by name.
fn parse(words: &[String], platform: Platform) -> Result<Vec<(Key, Value)>, CliError> {
    let pair = |w: &String| {
        let (name, value) = w
            .split_once('=')
            // each of the three is a word the caller typed
            .ok_or_else(|| CliError::said(Cause::Flow, format!("{w:?}: expected name=value")))?;
        let key = Key::named(name).ok_or_else(|| {
            let there = Key::ALL.map(Key::name).join(", ");
            CliError::said(
                Cause::Flow,
                format!("no setting named {name:?}; there are {there}"),
            )
        })?;
        if let Some(why) = key.missing_on(platform) {
            let why = format!("{name} on {}: {why}", platform.name());
            return Err(CliError::not_for_this_kind(
                Typed::SettingOfAnotherPlatform,
                why,
            ));
        }
        // a value the other platform takes is refused for this device's kind
        let value =
            key.parse(value, platform)
                .map_err(|why| match key.parse(value, other(platform)) {
                    Ok(_) => CliError::not_for_this_kind(Typed::SettingValueOfAnotherPlatform, why),
                    Err(_) => CliError::said(Cause::Flow, why),
                })?;
        Ok((key, value))
    };
    words.iter().map(pair).collect()
}
