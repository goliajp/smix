//! The sim-settings family: change a device's settings — orientation, appearance, locale and the rest.

use crate::CliError;
use crate::SimAction;
use crate::accessibility_cmd;
use crate::keyboard_cmd;
use crate::locale_cmd;
use crate::lock_cmd;
use crate::navigation_cmd;
use crate::orientation_cmd;
use crate::outcome::result::Outcome;
use crate::outcome::{Device, Verified, changes, fields};
use crate::resolve_device;
use crate::settings_cmd;
use crate::sim_split;
use serde_json::json;
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;
use smix_simctl::displays::Screen;
use smix_simctl::posture::{Folded, Posture};
use std::process::ExitCode;

/// What a fold came to. Only [`Folded::Read`] is a read of the posture
/// asked for: the lit panel tells closed from unfolded, and not open from
/// half-open.
fn folded(device: Device, posture: Posture, folded: Folded) -> Outcome {
    match folded {
        Folded::Read => changes::SIM_POSTURE
            .read(Some(device), Verified::read_as_asked(&folded))
            .after(&fields!({ "posture": posture.name() })),
        Folded::CannotTell => changes::SIM_POSTURE.unread(Some(device)),
        Folded::ReadOtherwise { screens, why } => {
            changes::SIM_POSTURE.read(Some(device), folded_otherwise(&screens, why).into())
        }
        Folded::StillChanging { older, newer, why } => changes::SIM_POSTURE.read(
            Some(device),
            Unverified::still_changing(why, lit(&older), lit(&newer)).into(),
        ),
        Folded::NotRead(why) => changes::SIM_POSTURE.read(Some(device), Verified::unread(why)),
    }
}

fn folded_otherwise(screens: &[Screen], why: String) -> Unverified {
    Unverified::differs(Cause::Device, lit(screens), why)
}

/// The lit panels, as the result names them.
fn lit(screens: &[Screen]) -> ReadValue {
    let lit: Vec<_> = screens
        .iter()
        .filter(|s| s.active)
        .map(|s| json!({"display": s.id, "primary": s.primary}))
        .collect();
    ReadValue::of(json!({"lit": lit}))
}

pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Posture { device, posture } => {
            let udid = resolve_device(&device)?;
            let read = simctl.fold(&udid, posture).await?;
            let name = posture.name();
            match &read {
                Folded::Read => println!("posture: {udid} is {name}"),
                Folded::CannotTell => println!(
                    "posture: {udid} was sent {name}, not read back: {}",
                    changes::SIM_POSTURE.why()
                ),
                Folded::ReadOtherwise { .. }
                | Folded::StillChanging { .. }
                | Folded::NotRead(_) => println!("posture: {udid} was sent {name}"),
            }
            let device = Device {
                id: udid,
                kind: crate::device_kind_of(&device),
            };
            folded(device, posture, read).print();
        }
        SimAction::Wake { device } => lock_cmd::wake(&device).await?,
        SimAction::StayAwake { device, state } => lock_cmd::stay_awake(&device, state).await?,
        SimAction::Lock(args) => lock_cmd::run(&simctl, args).await?,
        SimAction::Orientation(args) => orientation_cmd::run(&simctl, args).await?,
        SimAction::Accessibility(args) => accessibility_cmd::run(&simctl, args).await?,
        SimAction::Settings(args) => settings_cmd::run(&simctl, args).await?,
        SimAction::Navigation(args) => navigation_cmd::run(args).await?,
        SimAction::Split(args) => sim_split::run(args).await?,
        SimAction::Locale(args) => locale_cmd::run(&simctl, args).await?,
        SimAction::Keyboard(args) => keyboard_cmd::run(&simctl, args).await?,
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    fn said(posture: Posture, read: Folded) -> serde_json::Value {
        let device = Device {
            id: "U".into(),
            kind: DeviceKind::Simulator,
        };
        serde_json::to_value(folded(device, posture, read)).expect("a result serializes")
    }

    const POSTURES: [Posture; 3] = [Posture::Closed, Posture::HalfOpen, Posture::Open];

    fn readings() -> [Folded; 5] {
        [
            Folded::Read,
            Folded::CannotTell,
            Folded::ReadOtherwise {
                screens: vec![Screen {
                    id: 1,
                    primary: false,
                    active: true,
                }],
                why: "the outer panel is still lit".into(),
            },
            Folded::StillChanging {
                older: vec![],
                newer: vec![Screen {
                    id: 1,
                    primary: true,
                    active: true,
                }],
                why: "devicectl read two panels".into(),
            },
            Folded::NotRead("devicectl did not answer".into()),
        ]
    }

    /// A variant added to either enum stops this compiling until it is in
    /// the list above.
    fn every_variant_is_listed(posture: Posture, read: &Folded) {
        match posture {
            Posture::Closed | Posture::HalfOpen | Posture::Open => {}
        }
        match read {
            Folded::Read
            | Folded::CannotTell
            | Folded::ReadOtherwise { .. }
            | Folded::StillChanging { .. }
            | Folded::NotRead(_) => {}
        }
    }

    #[test]
    fn every_posture_ends_in_a_result_whatever_the_panel_read() {
        let (mut built, mut as_asked) = (0, 0);
        for posture in POSTURES {
            for read in readings() {
                every_variant_is_listed(posture, &read);
                let at = format!("{posture:?} {read:?}");
                let yes = read == Folded::Read;
                let got = said(posture, read);
                let object = got.as_object().unwrap_or_else(|| panic!("{at}: {got}"));
                // a reading that differs fails the command
                assert_eq!(object["ok"], object["readOutcome"] != "differs", "{at}");
                assert_eq!(object["verb"], "sim posture", "{at}");
                assert_eq!(object["verified"], yes, "{at}");
                match object["why"].as_str() {
                    Some(why) => assert!(!yes && !why.trim().is_empty(), "{at}: {got}"),
                    None => assert!(yes, "{at}: {got}"),
                }
                built += 1;
                as_asked += usize::from(yes);
            }
        }
        assert_eq!(built, POSTURES.len() * readings().len());
        assert_eq!(as_asked, POSTURES.len());
    }

    #[test]
    fn a_fold_is_verified_only_by_a_panel_that_tells_it_apart() {
        let got = said(Posture::Closed, Folded::Read);
        assert_eq!(got["verified"], true, "{got}");
        assert_eq!(got["after"], serde_json::json!({ "posture": "closed" }));

        let got = said(Posture::HalfOpen, Folded::CannotTell);
        assert_eq!(got["ok"], true, "{got}");
        assert_eq!(got["verified"], false, "{got}");
        assert_eq!(got["why"], changes::SIM_POSTURE.why(), "{got}");
        assert!(got["after"].is_null(), "{got}");

        let why =
            "the hinge report was sent and after 15 s the device still shows display 1 (outer) lit";
        let got = said(Posture::Open, Folded::NotRead(why.into()));
        assert_eq!(got["ok"], true, "{got}");
        assert_eq!(got["verified"], false, "{got}");
        assert_eq!(got["why"], why, "{got}");
        assert!(got["after"].is_null(), "{got}");
    }

    #[test]
    fn panels_still_changing_print_both_looks_older_first() {
        let lit = |id| {
            vec![Screen {
                id,
                primary: id == 1,
                active: true,
            }]
        };
        let (older, newer) = (lit(1), lit(3));
        let why = "devicectl read two panels".into();
        let got = said(Posture::Open, Folded::StillChanging { older, newer, why });
        assert_eq!(got["readOutcome"], "unread", "{got}");
        assert_eq!(
            got["lastReads"],
            json!([
                {"lit": [{"display": 1, "primary": true}]},
                {"lit": [{"display": 3, "primary": false}]},
            ]),
            "{got}"
        );
    }

    #[test]
    fn a_fold_mismatch_keeps_the_lit_panels() {
        let lit = Screen {
            id: 1,
            primary: true,
            active: true,
        };
        let dark = Screen {
            id: 2,
            primary: false,
            active: false,
        };
        let cases = [
            (
                vec![lit, dark],
                json!({"lit": [{"display": 1, "primary": true}]}),
            ),
            (
                vec![
                    Screen {
                        active: false,
                        ..lit
                    },
                    dark,
                ],
                json!({"lit": []}),
            ),
        ];
        let mut checked = 0;
        for (screens, expected) in cases {
            let not = folded_otherwise(&screens, "w".into());
            assert_eq!(not.read(), Some(&ReadValue::of(expected)));
            checked += 1;
        }
        assert_eq!(checked, 2);
    }

    #[test]
    fn panels_lit_otherwise_fail_the_fold() {
        let not = folded_otherwise(&[], "no panel is lit".into());
        crate::outcome::held::result_fails_on_what_it_read(
            changes::SIM_POSTURE.read(None, not.into()),
            "sim posture",
        );
    }
}
