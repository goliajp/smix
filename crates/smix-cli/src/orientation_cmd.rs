//! `smix sim orientation --device <device> <orientation>` — turn a simulator or
//! emulator the way the flow step `setOrientation` does, through the
//! device's runner.

use smix_driver::{Orientation, Platform};
use smix_simctl::SimctlClient;
use smix_simctl::posture::{Facing, Turned};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct OrientationArgs {
    /// Which device, by UDID, emulator serial or registry alias. Its
    /// runner must be up.
    #[arg(long)]
    pub device: String,
    /// `portrait`, `landscape` (= `landscapeLeft`), `landscapeLeft`,
    /// `landscapeRight` or `portraitUpsideDown`. On a tablet whose
    /// screen is landscape at rest, `portrait` still means portrait.
    #[arg(value_parser = parse_orientation)]
    pub orientation: Orientation,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub port: Option<u16>,
}

/// The names `setOrientation` takes in a flow, and its `landscape` alias.
pub fn parse_orientation(s: &str) -> Result<Orientation, String> {
    match s {
        "portrait" => Ok(Orientation::Portrait),
        "portraitUpsideDown" => Ok(Orientation::PortraitUpsideDown),
        "landscape" | "landscapeLeft" => Ok(Orientation::LandscapeLeft),
        "landscapeRight" => Ok(Orientation::LandscapeRight),
        other => Err(format!(
            "unknown orientation '{other}' — expected portrait | landscape | landscapeLeft | landscapeRight | portraitUpsideDown"
        )),
    }
}

pub async fn run(simctl: &SimctlClient, args: OrientationArgs) -> Result<(), crate::CliError> {
    let kind = crate::device_kind_of(&args.device);
    let udid = if kind == smix_simctl::registry::DeviceKind::Simulator {
        Some(crate::resolve_device(&args.device)?)
    } else {
        None
    };
    let (port, platform) =
        crate::runner_target::runner_dial_target(args.port, Some(&args.device), None)?;
    // turning the device turns every app on it, so it holds the lease
    let id = match &udid {
        Some(u) => u.clone(),
        None => crate::resolve_android_serial(&args.device)?,
    };
    let device = crate::outcome::Device {
        id: id.clone(),
        kind,
    };
    let turn = async {
        cmd_orientation(simctl, args, udid, port, platform, device)
            .await
            .map_err(crate::CliError::Other)
    };
    crate::device_for::holding(kind, &id, turn).await
}

async fn cmd_orientation(
    simctl: &SimctlClient,
    args: OrientationArgs,
    udid: Option<String>,
    port: u16,
    platform: Platform,
    device: crate::outcome::Device,
) -> Result<(), String> {
    // a foldable simulator ignores the runner's turn; the flow step goes
    // through Device Hub for it, and so does this
    if let Some(udid) = udid.as_deref() {
        let facing = match args.orientation {
            Orientation::Portrait => Facing::Portrait,
            Orientation::PortraitUpsideDown => Facing::PortraitUpsideDown,
            Orientation::LandscapeLeft => Facing::LandscapeLeft,
            Orientation::LandscapeRight => Facing::LandscapeRight,
        };
        match simctl.turn_foldable(udid, facing).await {
            Ok(Turned::Done) => return done(&args, device),
            Ok(Turned::NotFoldable | Turned::CannotTell) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    if udid.is_none() {
        lay_emulator(&args).await?;
    }
    crate::act::driver_for(platform, port)
        .set_orientation(args.orientation)
        .await
        .map_err(|e| e.to_prompt())?;
    done(&args, device)
}

/// Turn an emulator as a hand would: its gravity sensor reads the side
/// asked for as down, so an activity that follows the sensor and ignores
/// the user's rotation (`sensorLandscape`) turns as well. The runner's
/// turn then reads back the same way for every kind of activity.
async fn lay_emulator(args: &OrientationArgs) -> Result<(), String> {
    let serial = crate::resolve_android_serial(&args.device).map_err(|e| e.to_string())?;
    smix_adb::AdbClient::new()
        .lay_for_turn(&serial, args.orientation.quarter_turns())
        .await
        .map_err(|e| e.to_string())
}

/// Both ways of turning answer only once the orientation reads as asked:
/// a foldable waits until devicectl reports the facing, and a runner reads
/// the device's orientation after the turn and fails when it is another.
fn done(args: &OrientationArgs, device: crate::outcome::Device) -> Result<(), String> {
    let now = args.orientation.as_wire();
    println!("orientation: {} → {now}", args.device);
    crate::outcome::changes::SIM_ORIENTATION
        .done(Some(device), crate::outcome::Verified::Yes)
        .after(&crate::outcome::fields!({ "orientation": now }))
        .print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flow_name_and_the_landscape_alias_parse() {
        assert_eq!(parse_orientation("portrait"), Ok(Orientation::Portrait));
        assert_eq!(
            parse_orientation("landscape"),
            Ok(Orientation::LandscapeLeft)
        );
        assert_eq!(
            parse_orientation("landscapeRight"),
            Ok(Orientation::LandscapeRight)
        );
        assert_eq!(
            parse_orientation("portraitUpsideDown"),
            Ok(Orientation::PortraitUpsideDown)
        );
        assert!(
            parse_orientation("sideways")
                .unwrap_err()
                .contains("portrait |")
        );
    }
}
