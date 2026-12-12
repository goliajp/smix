//! `smix long-press <target>` and `smix drag <from> <to>` — a held touch,
//! in place or moved.

use std::time::Duration;

use smix_driver::Platform;
use smix_input::Drag;
use smix_selector::{Selector, describe_selector};

use crate::act::{ActError, driver_for, hit_check, parse_selector};
use crate::outcome::{Verified, changes};
use crate::platform::RunPlatform;
use crate::runner_target::{acted_on, runner_client};

/// What `smix long-press` was given.
#[derive(clap::Args, Debug)]
pub struct LongPressArgs {
    /// What to press, in `<kind>:<value>` shorthand, or `point:X%,Y%` for a
    /// place with nothing nameable, such as an empty spot on a home screen.
    pub target: String,
    /// How long the finger stays down, in milliseconds.
    #[arg(long, default_value_t = 500)]
    pub duration_ms: u64,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub port: Option<u16>,
    /// Device UDID, or an alias in this machine's registry.
    #[arg(long)]
    pub device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered.
    #[arg(long, value_enum)]
    pub platform: Option<RunPlatform>,
}

/// What `smix drag` was given.
#[derive(clap::Args, Debug)]
pub struct DragArgs {
    /// Where the finger goes down: `<kind>:<value>` or `point:X%,Y%`.
    pub from: String,
    /// Where it lifts, same forms.
    pub to: String,
    /// How long the finger stays still before moving, in milliseconds.
    /// Long enough for an icon or widget to come loose; on an iOS home
    /// screen a hold past about 700 ms opens the icon's menu first, and the
    /// move then picks a menu item instead of carrying the icon.
    #[arg(long, default_value_t = smix_input::DRAG_DEFAULT_HOLD_MS)]
    pub hold_ms: u64,
    /// How long the move takes, in milliseconds.
    #[arg(long, default_value_t = smix_input::DRAG_DEFAULT_DURATION_MS)]
    pub duration_ms: u64,
    /// How long the finger rests at the end before lifting, in
    /// milliseconds, so a drop target such as "Remove" sees it.
    #[arg(long, default_value_t = smix_input::DRAG_DEFAULT_RELEASE_MS)]
    pub release_ms: u64,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub port: Option<u16>,
    /// Device UDID, or an alias in this machine's registry.
    #[arg(long)]
    pub device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered.
    #[arg(long, value_enum)]
    pub platform: Option<RunPlatform>,
}

fn target(s: &str) -> Result<Selector, ActError> {
    parse_selector(s).map_err(|e| ActError::BadSelector(s.to_string(), e))
}

fn failed(e: smix_selector_resolver::failure::ExpectationFailure) -> ActError {
    ActError::prompt(e)
}

pub async fn cmd_long_press(
    args: LongPressArgs,
    port: u16,
    platform: Platform,
) -> Result<(), ActError> {
    let sel = target(&args.target)?;
    let d = driver_for(platform, port);
    let duration = Duration::from_millis(args.duration_ms);
    let verified = match sel {
        // A place, not an element: located, then pressed there.
        Selector::Point { .. } | Selector::OcrText { .. } => {
            let bound = smix_driver::TargetLook::for_all(&[&sel]);
            let (nx, ny) = smix_driver::locate_for(d.as_ref(), &sel, bound)
                .await
                .map_err(failed)?;
            let at = d
                .long_press_at_norm_coord(nx, ny, args.duration_ms)
                .await
                .map_err(failed)?;
            if let Some(c) = at.caveat() {
                println!("  {c}");
            }
            Verified::No("the press went to a place, not to a resolved element".into())
        }
        _ => {
            // the trait's long press keeps the timing and drops the verdict
            let pressed = match platform {
                Platform::Ios => {
                    let d = smix_driver::IosDriver::new(runner_client(port));
                    d.long_press_judged(&sel, duration, None).await
                }
                Platform::Android => {
                    let d = smix_driver::AndroidDriver::new(runner_client(port));
                    d.long_press_judged(&sel, duration, None).await
                }
            };
            hit_check(&pressed.map_err(failed)?.1)
        }
    };
    println!(
        "long-pressed {} for {} ms",
        describe_selector(&sel),
        args.duration_ms
    );
    changes::LONG_PRESS.done(acted_on(), verified).print();
    Ok(())
}

pub async fn cmd_drag(args: DragArgs, port: u16, platform: Platform) -> Result<(), ActError> {
    let (from, to) = (target(&args.from)?, target(&args.to)?);
    let d = driver_for(platform, port);
    let bound = smix_driver::TargetLook::for_all(&[&from, &to]);
    let [at_from, at_to] = smix_driver::locate_all_for(d.as_ref(), [&from, &to], bound)
        .await
        .map_err(|e| failed(e.as_drag_end([&from, &to])))?;
    let drag = Drag::new(at_from, at_to)
        .with_hold_ms(args.hold_ms)
        .with_duration_ms(args.duration_ms)
        .with_release_ms(args.release_ms);
    drag.check()
        .map_err(|why| ActError::BadSelector(format!("{} → {}", args.from, args.to), why))?;
    d.drag(&drag).await.map_err(failed)?;
    println!(
        "dragged ({:.3}, {:.3}) → ({:.3}, {:.3}): held {} ms, moved {} ms, rested {} ms — \
         not verified: check where the item landed with the next step",
        drag.from.0,
        drag.from.1,
        drag.to.0,
        drag.to.1,
        drag.hold_ms,
        drag.duration_ms,
        drag.release_ms
    );
    changes::DRAG.done(acted_on()).print();
    Ok(())
}

/// `smix tap point:…` — a place, not a thing: the touch goes straight to
/// the coordinate, as `tapOn: { point }` does, once the screen has stopped
/// moving, and the answer says when it had not.
pub async fn tap_point(d: &dyn smix_driver::Driver, nx: f64, ny: f64) -> Result<(), ActError> {
    let at = d
        .tap_at_norm_coord(nx, ny)
        .await
        .map_err(ActError::prompt)?;
    let note = at.caveat().map_or_else(String::new, |c| format!("\n  {c}"));
    println!(
        "tapped: point=({nx:.3}, {ny:.3}) — not verified: this path sends a touch without resolving a target{note}"
    );
    let unresolved = "this path sends a touch without resolving a target";
    changes::TAP
        .done(acted_on(), Verified::No(unresolved.into()))
        .noted()
        .print();
    Ok(())
}
