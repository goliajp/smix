//! `smix sim navigation --device <device> [three-button|gesture]` — switch an
//! emulator's system navigation, or print the one in use.

use serde_json::json;
use smix_adb::AdbClient;
use smix_adb::system_ui::{Navigation, NavigationError, NotSwitched};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;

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

/// Whose failure an unread or unsent navigation mode is.
fn failed(e: NavigationError) -> crate::CliError {
    let said = e.to_string();
    match e {
        NavigationError::Adb(e) => crate::CliError::adb_said(&e, said),
        // the device answered, and not with a mode
        NavigationError::NotAMode { .. } => crate::CliError::said(Cause::Device, said),
        // the caller asked for a mode that is only ever read
        NavigationError::TwoButtonIsReadOnly => crate::CliError::said(Cause::Flow, said),
    }
}

pub async fn run(args: NavigationArgs) -> Result<(), crate::CliError> {
    let serial = crate::resolve_android_serial(&args.device)?;
    let adb = AdbClient::new();
    let Some(mode) = args.mode else {
        let now = adb.navigation_mode(&serial).await.map_err(failed)?;
        println!("navigation: {serial} {}", now.as_str());
        return Ok(());
    };
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let s = serial.clone();
    let switched = crate::with_device_lease(&control, &serial, |leased| async move {
        let switched = adb.set_navigation_mode(&s, mode).await.map_err(failed)?;
        Ok((switched, leased))
    })
    .await?;
    let was = switched.was;
    if switched.not_as_asked.is_some() {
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
    said(device, mode, &switched).print();
    Ok(())
}

/// The result of a switch: what adb read of the setting and the bar
/// afterwards.
fn said(
    device: crate::outcome::Device,
    mode: Navigation,
    switched: &smix_adb::system_ui::Switched,
) -> crate::outcome::Outcome {
    let (verified, now) = match &switched.not_as_asked {
        None => (
            crate::outcome::Verified::read_as_asked(switched),
            Some(crate::outcome::fields!({ "navigation": mode.as_str() })),
        ),
        Some(NotSwitched::Unread(why)) => (crate::outcome::Verified::unread(why.clone()), None),
        Some(NotSwitched::ReadsOtherwise {
            setting,
            bar_px,
            why,
        }) => (
            switched_otherwise(*setting, *bar_px, why.clone()).into(),
            None,
        ),
        Some(NotSwitched::StillChanging { older, newer, why }) => (
            Unverified::still_changing(
                why.clone(),
                setting_and_bar(*older),
                setting_and_bar(*newer),
            )
            .into(),
            None,
        ),
    };
    crate::outcome::changes::SIM_NAVIGATION
        .done(Some(device), verified)
        .before(&crate::outcome::fields!({ "navigation": switched.was.as_str() }))
        .after_read(now.as_ref())
}

fn setting_and_bar((setting, bar_px): (Navigation, Option<i32>)) -> ReadValue {
    ReadValue::of(json!({"navigation": setting.as_str(), "barPx": bar_px}))
}

fn switched_otherwise(setting: Navigation, bar_px: Option<i32>, why: String) -> Unverified {
    Unverified::differs(Cause::Device, setting_and_bar((setting, bar_px)), why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::held::{devices, held};
    use smix_adb::system_ui::Switched;

    const MODES: [Navigation; 3] = [
        Navigation::ThreeButton,
        Navigation::TwoButton,
        Navigation::Gesture,
    ];

    /// Every mode asked for from every mode found, read as asked or not.
    #[test]
    fn every_switch_ends_in_a_result_whatever_was_found_and_read() {
        let (mut built, mut as_asked) = (0, 0);
        for device in devices() {
            for mode in MODES {
                // a mode added to the enum stops this compiling
                match mode {
                    Navigation::ThreeButton | Navigation::TwoButton | Navigation::Gesture => {}
                }
                for was in MODES {
                    for not_as_asked in [
                        None,
                        Some(NotSwitched::Unread("could not read the bar".into())),
                        Some(NotSwitched::ReadsOtherwise {
                            setting: Navigation::ThreeButton,
                            bar_px: Some(48),
                            why: "the bar still shows three buttons".into(),
                        }),
                        Some(NotSwitched::StillChanging {
                            older: (Navigation::ThreeButton, Some(132)),
                            newer: (Navigation::ThreeButton, None),
                            why: "the bar was still moving".into(),
                        }),
                    ] {
                        let yes = not_as_asked.is_none();
                        let switched = Switched { was, not_as_asked };
                        let at = format!("{device:?} {mode:?} {switched:?}");
                        let device = device.clone();
                        held("sim navigation", yes, &at, || said(device, mode, &switched));
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
        assert_eq!(built, 4 * MODES.len() * MODES.len() * 4);
        assert_eq!(as_asked, 4 * MODES.len() * MODES.len());
    }
    #[test]
    fn only_the_two_offered_modes_parse() {
        assert_eq!(parse_mode("Three-Button"), Ok(Navigation::ThreeButton));
        assert_eq!(parse_mode("gesture"), Ok(Navigation::Gesture));
        assert!(parse_mode("two-button").is_err());
        assert!(parse_mode("3").is_err());
    }

    #[test]
    fn a_bar_still_changing_prints_both_looks_older_first() {
        let switched = Switched {
            was: Navigation::ThreeButton,
            not_as_asked: Some(NotSwitched::StillChanging {
                older: (Navigation::ThreeButton, Some(132)),
                newer: (Navigation::Gesture, Some(132)),
                why: "w".into(),
            }),
        };
        let device = devices().into_iter().next().expect("a device");
        let got = serde_json::to_value(said(device, Navigation::Gesture, &switched))
            .expect("a result serializes");
        assert_eq!(
            got["lastReads"],
            json!([
                {"navigation": "three-button", "barPx": 132},
                {"navigation": "gesture", "barPx": 132},
            ]),
            "{got}"
        );
    }

    #[test]
    fn a_navigation_mismatch_keeps_the_mode_and_bar() {
        let cases = [
            (Some(48), json!({"navigation": "three-button", "barPx": 48})),
            (None, json!({"navigation": "three-button", "barPx": null})),
        ];
        let mut checked = 0;
        for (bar_px, expected) in cases {
            let not = switched_otherwise(Navigation::ThreeButton, bar_px, "w".into());
            assert_eq!(not.read(), Some(&ReadValue::of(expected)));
            checked += 1;
        }
        assert_eq!(checked, 2);
    }

    #[test]
    fn a_mode_read_otherwise_fails_the_switch() {
        let not = switched_otherwise(
            Navigation::ThreeButton,
            Some(48),
            "reads three-button".into(),
        );
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_NAVIGATION.done(None, not.into()),
            "sim navigation",
        );
    }
}
