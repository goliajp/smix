//! The sim-settings family: change a device's settings — orientation, appearance, locale and the rest.

use crate::CliError;
use crate::SimAction;
use crate::accessibility_cmd;
use crate::keyboard_cmd;
use crate::locale_cmd;
use crate::lock_cmd;
use crate::navigation_cmd;
use crate::orientation_cmd;
use crate::resolve_device;
use crate::settings_cmd;
use crate::sim_split;
use smix_simctl::SimctlClient;
use std::process::ExitCode;
pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Posture { device, posture } => {
            let udid = resolve_device(&device)?;
            // returns once devicectl reads the panel this posture lights as the lit one
            simctl.set_posture(&udid, posture).await?;
            println!("posture: {udid} is {}", posture.name());
            crate::outcome::changes::SIM_POSTURE
                .done(
                    Some(crate::outcome::Device {
                        id: udid,
                        kind: crate::device_kind_of(&device),
                    }),
                    crate::outcome::Verified::Yes,
                )
                .after(&crate::outcome::fields!({ "posture": posture.name() }))
                .print();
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
