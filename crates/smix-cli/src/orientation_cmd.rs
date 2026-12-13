//! `smix sim orientation --device <device> <orientation>` — turn a simulator or
//! emulator the way the flow step `setOrientation` does, through the
//! device's runner.

use crate::CliError;
use crate::outcome::Verified;
use crate::outcome::looked;
use smix_driver::{Orientation, Platform, looked::Unverified};
use smix_runner_wire::Rect;
use smix_simctl::SimctlClient;
use smix_simctl::posture::{Facing, Turned};

mod read;
use read::{Read, app_turned, turned_otherwise, turned_to, verdict};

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
    let turn = async { cmd_orientation(simctl, args, udid, port, platform, device).await };
    crate::device_for::holding(kind, &id, turn).await
}

async fn cmd_orientation(
    simctl: &SimctlClient,
    args: OrientationArgs,
    udid: Option<String>,
    port: u16,
    platform: Platform,
    device: crate::outcome::Device,
) -> Result<(), CliError> {
    // a foldable simulator ignores the runner's turn; the flow step goes
    // through Device Hub for it, and so does this
    let mut may_fold = false;
    if let Some(udid) = udid.as_deref() {
        let facing = match args.orientation {
            Orientation::Portrait => Facing::Portrait,
            Orientation::PortraitUpsideDown => Facing::PortraitUpsideDown,
            Orientation::LandscapeLeft => Facing::LandscapeLeft,
            Orientation::LandscapeRight => Facing::LandscapeRight,
        };
        match simctl.turn_foldable(udid, facing).await {
            Ok(Turned::Done) => return done(&args, device, Read::Devicectl, None),
            Ok(Turned::ReadOtherwise { now, why }) => {
                let read = Read::DevicectlNot(turned_otherwise(now, why));
                return done(&args, device, read, None);
            }
            Ok(Turned::NotRead(why)) => {
                let read = Read::DevicectlNot(Unverified::unread(why));
                return done(&args, device, read, None);
            }
            Ok(Turned::NotFoldable) => {}
            Ok(Turned::CannotTell) => may_fold = true,
            Err(e) => return Err(e.into()),
        }
    }
    if udid.is_none() {
        lay_emulator(&args).await?;
    }
    let (read, app) = match platform {
        Platform::Android => {
            let runner = crate::runner_target::runner_client(port);
            let turn = smix_driver::AndroidDriver::new(runner)
                .turn(args.orientation)
                .await
                .map_err(|e| CliError::driver(&e, e.to_prompt()))?;
            (Read::AndroidRunner(turn), None)
        }
        Platform::Ios => {
            crate::act::driver_for(platform, port)
                .set_orientation(args.orientation)
                .await
                .map_err(|e| CliError::driver(&e, e.to_prompt()))?;
            if may_fold {
                (Read::MayFold, None)
            } else {
                // the runner's turn answers before anything is read, and a
                // device still turning can read the way asked and come to
                // rest another way: it is asked until it has stayed that way
                let runner = crate::runner_target::runner_client(port);
                // a runner without the route ends the looking as a failed read does
                let look = || async {
                    let read = runner.coordinate_space(0.5, 0.5).await;
                    facing(read.map(|space| space.map(|s| s.device_orientation)))
                };
                let as_asked = |said: &String| turned_to(said) == Some(args.orientation);
                match looked::until_it_stays(look, as_asked).await {
                    Ok(read) => {
                        // the orientation read is the runner's own value;
                        // whether the app's layout followed it is its frame
                        let app = runner.coordinate_space(0.5, 0.5).await;
                        let frame = app.ok().flatten().map(|space| space.app_frame);
                        (Read::IosRunner(Ok(Some(read))), Some(frame))
                    }
                    Err(None) => (Read::IosRunner(Ok(None)), None),
                    Err(Some(e)) => (Read::IosRunner(Err(e)), None),
                }
            }
        }
    };
    done(&args, device, read, app)
}

/// Turn an emulator as a hand would: its gravity sensor reads the side
/// asked for as down, so an activity that follows the sensor and ignores
/// the user's rotation (`sensorLandscape`) turns as well. The runner's
/// turn then reads back the same way for every kind of activity.
async fn lay_emulator(args: &OrientationArgs) -> Result<(), CliError> {
    let serial = crate::resolve_android_serial(&args.device)?;
    smix_adb::AdbClient::new()
        .lay_for_turn(&serial, args.orientation.quarter_turns())
        .await
        .map_err(CliError::adb)
}

/// One look at the facing: what the runner named, or the end of the
/// looking with why, which is `None` for a runner without the route.
fn facing(
    read: Result<Option<String>, smix_driver::RunnerTransportError>,
) -> Result<String, Option<String>> {
    match read {
        Ok(Some(named)) => Ok(named),
        Ok(None) => Err(None),
        Err(e) => Err(Some(e.and_what_next(e.to_string()))),
    }
}

/// `app` is the app's frame read after the turn, `None` inside when that
/// read did not answer; `None` where the turn's path reads no frame.
fn done(
    args: &OrientationArgs,
    device: crate::outcome::Device,
    read: Read,
    app: Option<Option<Rect>>,
) -> Result<(), CliError> {
    let asked = args.orientation.as_wire();
    let (now, verified) = verdict(args.orientation, read);
    if matches!(verified, Verified::Matched(_)) {
        println!("orientation: {} → {asked}", args.device);
    } else {
        println!("orientation: {} was sent {asked}", args.device);
    }
    turned(
        device,
        now,
        verified,
        app.map(|frame| (args.orientation, frame)),
    )
    .print();
    Ok(())
}

/// The result of a turn, with the orientation when one was read and,
/// beside it, the app's frame and whether it lies the way asked.
fn turned(
    device: crate::outcome::Device,
    now: Option<&'static str>,
    verified: Verified,
    app: Option<(Orientation, Option<Rect>)>,
) -> crate::outcome::Outcome {
    let result = crate::outcome::changes::SIM_ORIENTATION.done(Some(device), verified);
    let Some(now) = now else {
        return result;
    };
    let mut after = crate::outcome::fields!({ "orientation": now });
    if let Some((asked, frame)) = app {
        let turned = frame.and_then(|frame| app_turned(asked, frame));
        after.insert("appFrame".into(), serde_json::json!(frame));
        after.insert("appTurned".into(), serde_json::json!(turned));
    }
    result.after(&after)
}

#[cfg(test)]
mod tests;
