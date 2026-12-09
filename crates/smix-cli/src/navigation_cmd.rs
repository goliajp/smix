//! `smix sim navigation --device <device> [three-button|gesture]` — switch an
//! emulator's system navigation, or print the one in use.

use smix_adb::{AdbClient, system_ui::Navigation};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct NavigationArgs {
    /// Which emulator, by serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// `three-button` or `gesture`. Left out, print the navigation in use
    /// and change nothing.
    #[arg(value_parser = parse_mode)]
    pub mode: Option<Navigation>,
}

pub fn parse_mode(s: &str) -> Result<Navigation, String> {
    match s.to_ascii_lowercase().as_str() {
        "three-button" => Ok(Navigation::ThreeButton),
        "gesture" => Ok(Navigation::Gesture),
        other => Err(format!(
            "expected 'three-button' or 'gesture', got {other:?}"
        )),
    }
}

pub async fn run(args: NavigationArgs) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(&args.device)?;
    let adb = AdbClient::new();
    let Some(mode) = args.mode else {
        let now = adb
            .navigation_mode(&serial)
            .await
            .map_err(crate::CliError::Other)?;
        println!("navigation: {serial} {}", now.as_str());
        return Ok(());
    };
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let s = serial.clone();
    let switched = crate::with_device_lease(&control, &serial, |leased| async move {
        let switched = adb
            .set_navigation_mode(&s, mode)
            .await
            .map_err(crate::CliError::Other)?;
        Ok((switched, leased))
    })
    .await?;
    let was = switched.was;
    if switched.unread.is_some() {
        println!("navigation: {serial} was asked for {}", mode.as_str());
    } else if was == mode {
        println!("navigation: {serial} was already {}", mode.as_str());
    } else {
        println!("navigation: {serial} {} → {}", was.as_str(), mode.as_str());
    }
    let device = crate::outcome::Device {
        id: serial,
        kind: crate::device_kind_of(&args.device),
    };
    // what adb read of the setting and the bar after the switch
    let (verified, now) = match &switched.unread {
        None => (
            crate::outcome::Verified::read_as_asked(&switched),
            Some(crate::outcome::fields!({ "navigation": mode.as_str() })),
        ),
        Some(why) => (crate::outcome::Verified::No(why.clone()), None),
    };
    crate::outcome::changes::SIM_NAVIGATION
        .done(Some(device), verified)
        .before(&crate::outcome::fields!({ "navigation": was.as_str() }))
        .after_read(now.as_ref())
        .print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_two_offered_modes_parse() {
        assert_eq!(parse_mode("Three-Button"), Ok(Navigation::ThreeButton));
        assert_eq!(parse_mode("gesture"), Ok(Navigation::Gesture));
        assert!(parse_mode("two-button").is_err());
        assert!(parse_mode("3").is_err());
    }
}
