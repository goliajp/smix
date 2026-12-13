//! `smix sim orientation --device <device> <orientation>` — turn a simulator or
//! emulator the way the flow step `setOrientation` does, through the
//! device's runner.

use crate::CliError;
use crate::outcome::Verified;
use crate::outcome::looked::{self, Stayed};
use smix_driver::{Orientation, Platform, Turn, looked::Unverified};
use smix_error::Cause;
use smix_runner_wire::ReadValue;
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
            Ok(Turned::Done) => return done(&args, device, Read::Devicectl),
            Ok(Turned::ReadOtherwise { now, why }) => {
                return done(
                    &args,
                    device,
                    Read::DevicectlNot(turned_otherwise(now, why)),
                );
            }
            Ok(Turned::NotRead(why)) => {
                return done(&args, device, Read::DevicectlNot(Unverified::unread(why)));
            }
            Ok(Turned::NotFoldable) => {}
            Ok(Turned::CannotTell) => may_fold = true,
            Err(e) => return Err(e.into()),
        }
    }
    if udid.is_none() {
        lay_emulator(&args).await?;
    }
    let read = match platform {
        Platform::Android => {
            let runner = crate::runner_target::runner_client(port);
            let turn = smix_driver::AndroidDriver::new(runner)
                .turn(args.orientation)
                .await
                .map_err(|e| CliError::driver(&e, e.to_prompt()))?;
            Read::AndroidRunner(turn)
        }
        Platform::Ios => {
            crate::act::driver_for(platform, port)
                .set_orientation(args.orientation)
                .await
                .map_err(|e| CliError::driver(&e, e.to_prompt()))?;
            if may_fold {
                Read::MayFold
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
                Read::IosRunner(match looked::until_it_stays(look, as_asked).await {
                    Ok(read) => Ok(Some(read)),
                    Err(None) => Ok(None),
                    Err(Some(e)) => Err(e),
                })
            }
        }
    };
    done(&args, device, read)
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

/// What was read of the device after the turn was sent.
#[derive(Debug)]
enum Read {
    /// devicectl read a foldable's lit screen facing the way asked.
    Devicectl,
    /// A foldable's turn was sent and devicectl did not read the facing.
    DevicectlNot(Unverified),
    /// devicectl could not say whether the simulator folds, and the
    /// runner's turn was sent.
    MayFold,
    /// `deviceOrientation` of the iOS runner's `/coordinate-space`, asked
    /// after its turn, as it was last read and whether it stayed the way
    /// asked; `None` from a runner without the route.
    IosRunner(Result<Option<(String, Stayed)>, String>),
    /// The Android runner's own read of the display's rotation.
    AndroidRunner(Turn),
}

/// The orientation `/coordinate-space` names in `deviceOrientation`.
///
/// The route names the two landscapes as the interface would: a device
/// turned `landscapeLeft`, which is what `/set-orientation` is sent, reads
/// there as `landscapeRight`, and the other way about. `faceUp`, `faceDown`
/// and `unknown` are no orientation a turn asks for.
fn turned_to(device_orientation: &str) -> Option<Orientation> {
    match device_orientation {
        "portrait" => Some(Orientation::Portrait),
        "portraitUpsideDown" => Some(Orientation::PortraitUpsideDown),
        "landscapeRight" => Some(Orientation::LandscapeLeft),
        "landscapeLeft" => Some(Orientation::LandscapeRight),
        _ => None,
    }
}

fn turned_otherwise(now: String, why: String) -> Unverified {
    Unverified::differs(Cause::Device, ReadValue::word(now), why)
}

/// The orientation read after the turn, when one was, and whether it is
/// the one asked for.
fn verdict(asked: Orientation, read: Read) -> (Option<&'static str>, Verified) {
    let unread = |why: String| (None, Verified::unread(why));
    match read {
        Read::Devicectl | Read::AndroidRunner(Turn::Read) => {
            (Some(asked.as_wire()), Verified::read_as_asked(&read))
        }
        Read::DevicectlNot(not) => (None, not.into()),
        Read::MayFold => unread(
            "devicectl could not read this simulator's screens, so smix cannot tell whether it \
             folds, and a foldable takes the runner's turn without turning"
                .into(),
        ),
        Read::AndroidRunner(Turn::ReadOtherwise(saw)) => (
            None,
            Verified::differs(
                Cause::Device,
                ReadValue::flag(false),
                format!("the turn was made and the display's rotation reads otherwise: {saw}"),
            ),
        ),
        Read::IosRunner(Err(e)) => unread(format!(
            "the device's orientation could not be read after the turn: {e}"
        )),
        Read::IosRunner(Ok(None)) => unread(
            "this runner has no /coordinate-space route, so the device's orientation was not \
             read after the turn"
                .into(),
        ),
        Read::IosRunner(Ok(Some((said, Stayed::Stayed)))) => {
            (Some(asked.as_wire()), Verified::read_as_asked(&said))
        }
        Read::IosRunner(Ok(Some((said, Stayed::Lost(times))))) => {
            let now = turned_to(&said);
            let was = format_args!("the runner read the device as {}", asked.as_wire());
            let why = looked::and_did_not_stay(was, times, format_args!("it now {}", reads(&said)));
            match now {
                Some(now) => (
                    Some(now.as_wire()),
                    Verified::differs(Cause::Device, ReadValue::word(now.as_wire()), why),
                ),
                None => (None, Verified::unread(why)),
            }
        }
        Read::IosRunner(Ok(Some((said, Stayed::Never)))) => match turned_to(&said) {
            Some(now) => (
                Some(now.as_wire()),
                Verified::differs(
                    Cause::Device,
                    ReadValue::word(now.as_wire()),
                    looked::for_the_bound(format_args!(
                        "asked for {} and the runner {}",
                        asked.as_wire(),
                        reads(&said)
                    )),
                ),
            ),
            None => unread(looked::for_the_bound(format_args!(
                "the runner {}",
                reads(&said)
            ))),
        },
    }
}

/// What the runner reads the device as, from `deviceOrientation`.
fn reads(device_orientation: &str) -> String {
    match turned_to(device_orientation) {
        Some(now) => format!("reads the device as {}", now.as_wire()),
        None => format!("reads the device's orientation as {device_orientation}"),
    }
}

fn done(
    args: &OrientationArgs,
    device: crate::outcome::Device,
    read: Read,
) -> Result<(), CliError> {
    let asked = args.orientation.as_wire();
    let (now, verified) = verdict(args.orientation, read);
    if matches!(verified, Verified::Matched(_)) {
        println!("orientation: {} → {asked}", args.device);
    } else {
        println!("orientation: {} was sent {asked}", args.device);
    }
    turned(device, now, verified).print();
    Ok(())
}

/// The result of a turn, with the orientation when one was read.
fn turned(
    device: crate::outcome::Device,
    now: Option<&'static str>,
    verified: Verified,
) -> crate::outcome::Outcome {
    let result = crate::outcome::changes::SIM_ORIENTATION.done(Some(device), verified);
    match now {
        Some(now) => result.after(&crate::outcome::fields!({ "orientation": now })),
        None => result,
    }
}

#[cfg(test)]
mod tests;
