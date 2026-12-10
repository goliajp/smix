//! `smix sim orientation --device <device> <orientation>` — turn a simulator or
//! emulator the way the flow step `setOrientation` does, through the
//! device's runner.

use crate::outcome::{Verified, looked};
use smix_driver::{Orientation, Platform, Turn};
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
            Ok(Turned::NotRead(why)) => return done(&args, device, Read::DevicectlNot(why)),
            Ok(Turned::NotFoldable) => {}
            Ok(Turned::CannotTell) => may_fold = true,
            Err(e) => return Err(e.to_string()),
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
                .map_err(|e| e.to_prompt())?;
            Read::AndroidRunner(turn)
        }
        Platform::Ios => {
            crate::act::driver_for(platform, port)
                .set_orientation(args.orientation)
                .await
                .map_err(|e| e.to_prompt())?;
            if may_fold {
                Read::MayFold
            } else {
                // the runner's turn answers before anything is read, so the
                // device is asked which way it is turned until it is that way
                let runner = crate::runner_target::runner_client(port);
                let look = || async {
                    let space = runner.coordinate_space(0.5, 0.5).await;
                    space
                        .map(|s| s.map(|s| s.device_orientation))
                        .map_err(|e| e.to_string())
                };
                let as_asked = |said: &Option<String>| {
                    said.as_deref()
                        .is_none_or(|said| turned_to(said) == Some(args.orientation))
                };
                Read::IosRunner(looked::until(look, as_asked).await)
            }
        }
    };
    done(&args, device, read)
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

/// What was read of the device after the turn was sent.
#[derive(Debug)]
enum Read {
    /// devicectl read a foldable's lit screen facing the way asked.
    Devicectl,
    /// A foldable's turn was sent and devicectl did not read the facing.
    DevicectlNot(String),
    /// devicectl could not say whether the simulator folds, and the
    /// runner's turn was sent.
    MayFold,
    /// `deviceOrientation` of the iOS runner's `/coordinate-space`, asked
    /// after its turn; `None` from a runner without the route.
    IosRunner(Result<Option<String>, String>),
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

/// The orientation read after the turn, when one was, and whether it is
/// the one asked for.
fn verdict(asked: Orientation, read: Read) -> (Option<&'static str>, Verified) {
    let no = |why: String| (None, Verified::No(why));
    match read {
        Read::Devicectl | Read::AndroidRunner(Turn::Read) => {
            (Some(asked.as_wire()), Verified::read_as_asked(&read))
        }
        Read::DevicectlNot(why) => no(why),
        Read::MayFold => no(
            "devicectl could not read this simulator's screens, so smix cannot tell whether it \
             folds, and a foldable takes the runner's turn without turning"
                .into(),
        ),
        Read::AndroidRunner(Turn::ReadOtherwise(saw)) => no(format!(
            "the turn was made and the display's rotation reads otherwise: {saw}"
        )),
        Read::IosRunner(Err(e)) => no(format!(
            "the device's orientation could not be read after the turn: {e}"
        )),
        Read::IosRunner(Ok(None)) => no(
            "this runner has no /coordinate-space route, so the device's orientation was not \
             read after the turn"
                .into(),
        ),
        Read::IosRunner(Ok(Some(said))) => match turned_to(&said) {
            Some(now) if now == asked => (Some(now.as_wire()), Verified::read_as_asked(&now)),
            Some(now) => (
                Some(now.as_wire()),
                Verified::No(looked::for_the_bound(format_args!(
                    "asked for {} and the runner reads the device as {}",
                    asked.as_wire(),
                    now.as_wire()
                ))),
            ),
            None => no(looked::for_the_bound(format_args!(
                "the runner reads the device's orientation as {said}"
            ))),
        },
    }
}

fn done(args: &OrientationArgs, device: crate::outcome::Device, read: Read) -> Result<(), String> {
    let asked = args.orientation.as_wire();
    let (now, verified) = verdict(args.orientation, read);
    if matches!(verified, Verified::Yes(_)) {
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
mod tests {
    use super::*;
    use crate::outcome::held::{devices, held};

    /// Everything a turn can be followed by; `route` is what
    /// `/coordinate-space` would name the orientation asked for.
    fn reads(route: &str) -> Vec<(Read, bool)> {
        let said = |s: &str| Read::IosRunner(Ok(Some(s.to_owned())));
        let mut reads = vec![
            (Read::Devicectl, true),
            (
                Read::DevicectlNot("devicectl reads landscapeLeft".into()),
                false,
            ),
            (Read::MayFold, false),
            (Read::IosRunner(Err("connection refused".into())), false),
            (Read::IosRunner(Ok(None)), false),
            (Read::AndroidRunner(Turn::Read), true),
            (
                Read::AndroidRunner(Turn::ReadOtherwise("the display stayed".into())),
                false,
            ),
        ];
        for name in [
            "portrait",
            "portraitUpsideDown",
            "landscapeRight",
            "landscapeLeft",
        ] {
            reads.push((said(name), name == route));
        }
        reads.extend([(said("faceUp"), false), (said(""), false)]);
        for (read, _) in &reads {
            // a variant added to either enum stops this compiling
            match read {
                Read::Devicectl
                | Read::DevicectlNot(_)
                | Read::MayFold
                | Read::IosRunner(_)
                | Read::AndroidRunner(Turn::Read | Turn::ReadOtherwise(_)) => {}
            }
        }
        reads
    }

    #[test]
    fn every_turn_ends_in_a_result_whatever_was_read_of_the_device() {
        let (mut built, mut as_asked, mut asked_for) = (0, 0, 0);
        for asked in [
            Orientation::Portrait,
            Orientation::PortraitUpsideDown,
            Orientation::LandscapeLeft,
            Orientation::LandscapeRight,
        ] {
            let route = match asked {
                Orientation::Portrait => "portrait",
                Orientation::PortraitUpsideDown => "portraitUpsideDown",
                Orientation::LandscapeLeft => "landscapeRight",
                Orientation::LandscapeRight => "landscapeLeft",
            };
            asked_for += 1;
            for device in devices() {
                for (read, yes) in reads(route) {
                    let at = format!("{asked:?} {device:?} {read:?}");
                    let device = device.clone();
                    held("sim orientation", yes, &at, || {
                        let (now, verified) = verdict(asked, read);
                        turned(device, now, verified)
                    });
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(asked_for, 4);
        assert_eq!(built, 4 * 4 * 13);
        assert_eq!(as_asked, 4 * 4 * 3);
    }

    #[test]
    fn a_turn_is_verified_only_by_a_read_that_agrees() {
        let asked = Orientation::LandscapeLeft;
        let ios = |read: Result<Option<&str>, &str>| {
            verdict(
                asked,
                Read::IosRunner(read.map(|s| s.map(str::to_owned)).map_err(str::to_owned)),
            )
        };
        // the route names a device turned landscapeLeft as the interface does
        assert_eq!(
            ios(Ok(Some("landscapeRight"))),
            (Some("landscapeLeft"), Verified::read_in_a_test())
        );
        assert_eq!(
            ios(Ok(Some("portrait"))),
            (
                Some("portrait"),
                Verified::No(
                    "asked for landscapeLeft and the runner reads the device as portrait after looking \
                     for 3 s"
                        .into()
                )
            )
        );
        assert_eq!(
            ios(Ok(Some("landscapeLeft"))),
            (
                Some("landscapeRight"),
                Verified::No(
                    "asked for landscapeLeft and the runner reads the device as landscapeRight after \
                     looking for 3 s"
                        .into()
                )
            )
        );
        assert_eq!(
            ios(Ok(Some("unknown"))),
            (
                None,
                Verified::No(
                    "the runner reads the device's orientation as unknown after looking for 3 s"
                        .into()
                )
            )
        );
        assert_eq!(
            ios(Err("connection refused")),
            (
                None,
                Verified::No(
                    "the device's orientation could not be read after the turn: connection refused"
                        .into()
                )
            )
        );
        let (now, verified) = ios(Ok(None));
        assert_eq!(now, None);
        assert!(
            matches!(&verified, Verified::No(why) if why.contains("no /coordinate-space route")),
            "{verified:?}"
        );
    }

    #[test]
    fn a_simulator_that_may_fold_is_not_verified_by_the_runner_s_turn() {
        let (now, verified) = verdict(Orientation::Portrait, Read::MayFold);
        assert_eq!(now, None);
        assert!(
            matches!(&verified, Verified::No(why) if why.contains("cannot tell whether it folds")),
            "{verified:?}"
        );
        assert_eq!(
            verdict(Orientation::Portrait, Read::Devicectl),
            (Some("portrait"), Verified::read_in_a_test())
        );
        assert_eq!(
            verdict(
                Orientation::Portrait,
                Read::DevicectlNot("devicectl reads landscapeLeft".into())
            ),
            (None, Verified::No("devicectl reads landscapeLeft".into()))
        );
    }

    #[test]
    fn an_emulator_s_turn_is_what_its_runner_read_of_the_rotation() {
        assert_eq!(
            verdict(Orientation::LandscapeRight, Read::AndroidRunner(Turn::Read)),
            (Some("landscapeRight"), Verified::read_in_a_test())
        );
        assert_eq!(
            verdict(
                Orientation::LandscapeRight,
                Read::AndroidRunner(Turn::ReadOtherwise("the display stayed".into()))
            ),
            (
                None,
                Verified::No(
                    "the turn was made and the display's rotation reads otherwise: the display stayed"
                        .into()
                )
            )
        );
    }

    #[test]
    fn every_orientation_a_turn_asks_for_is_read_from_the_route_s_name() {
        let mut read = 0;
        for (said, o) in [
            ("portrait", Orientation::Portrait),
            ("portraitUpsideDown", Orientation::PortraitUpsideDown),
            ("landscapeRight", Orientation::LandscapeLeft),
            ("landscapeLeft", Orientation::LandscapeRight),
        ] {
            assert_eq!(turned_to(said), Some(o), "{said}");
            read += 1;
        }
        assert_eq!(read, 4);
        for said in ["faceUp", "faceDown", "unknown", ""] {
            assert_eq!(turned_to(said), None, "{said}");
        }
    }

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
