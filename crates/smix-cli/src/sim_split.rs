//! `smix sim split`: two apps side by side on an emulator, at a chosen
//! share of the screen, and back to one.

use std::time::Instant;

use smix_adb::{AdbClient, Bounds, Stacks, split_pair};
use smix_sdk::device_control::DeviceControl;

use crate::CliError;
use crate::outcome::Verified;
use crate::outcome::looked::{self, AtDeadline};
use result::Said;
use serde_json::json;
use settle::{LastLooks, POLL, SETTLE_WITHIN, arrangement, came_to_rest, in_words, settle};
use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;

mod leave;
mod result;
mod settle;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct SplitArgs {
    /// Which emulator, by serial or registry alias.
    #[arg(long)]
    pub device: String,
    /// The app on the left (top when upright): its package, launched if needed.
    #[arg(long, required_unless_present = "exit", conflicts_with = "exit")]
    pub primary: Option<String>,
    /// The app on the other side: its package, launched if it is not
    /// running. Without it, the app in front now takes that side.
    #[arg(long, conflicts_with = "exit")]
    pub secondary: Option<String>,
    /// The primary app's share of the screen, between 0 and 1. The divider
    /// is dragged there and stops where the device lets it — 1/3, 1/2 and
    /// 2/3 on a stock tablet; the command fails if it stopped more than
    /// 0.05 away and says where. Without it, the device's own split.
    #[arg(long, value_parser = parse_ratio, conflicts_with = "exit")]
    pub ratio: Option<f64>,
    /// Leave split screen.
    #[arg(long)]
    pub exit: bool,
    /// With `--exit`: the package that fills the screen afterwards (the
    /// left or top app when not given).
    #[arg(long, requires = "exit")]
    pub keep: Option<String>,
}

fn parse_ratio(s: &str) -> Result<f64, String> {
    match s.trim().parse::<f64>() {
        Ok(r) if r > 0.0 && r < 1.0 => Ok(r),
        _ => Err(format!("expected a number between 0 and 1, got `{s}`")),
    }
}

/// How far from the asked share the divider may stop.
const RATIO_SLACK: f64 = 0.05;

/// Arranging the screen moves every app on it, so it holds the lease.
pub async fn run(args: SplitArgs) -> Result<(), CliError> {
    let serial = crate::resolve_android_serial(&args.device)?;
    let kind = crate::device_kind_of(&args.device);
    let said = crate::device_for::holding(kind, &serial, split(&args, &serial)).await?;
    said.result(crate::outcome::Device { id: serial, kind })
        .print();
    Ok(())
}

async fn split(args: &SplitArgs, serial: &str) -> Result<Said, CliError> {
    let adb = AdbClient::new();
    if args.exit {
        return leave::leave(&adb, serial, args.keep.as_deref()).await;
    }
    let primary = args.primary.as_deref().unwrap_or_default();
    let before = stacks(&adb, serial).await?;
    if let Some((a, b)) = split_pair(&before) {
        let (a, b, device) = (a.package, b.package, &args.device);
        return Err(CliError::said(
            Cause::Device,
            format!(
                "{serial} is already split ({a} | {b}); `smix sim split --device {device} --exit` first"
            ),
        ));
    }
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let launch = |pkg: String| {
        let (control, serial) = (&control, serial);
        async move {
            control
                .launch(serial, &pkg)
                .await
                .map_err(|e| CliError::tool_said(&e, format!("could not launch {pkg}: {e}")))
        }
    };
    let other = match &args.secondary {
        Some(pkg) => {
            launch(pkg.clone()).await?;
            pkg.clone()
        }
        // the caller left out the second app and nothing in front stands in
        None => front_app(&before, primary).ok_or_else(|| {
            let why = format!(
                "nothing in front of {serial} to share the screen with {primary}: \
                 name it with --secondary"
            );
            CliError::said(Cause::Flow, why)
        })?,
    };
    launch(primary.to_string()).await?;
    let task = stacks(&adb, serial)
        .await?
        .tasks
        .into_iter()
        .find(|t| t.package == primary && !t.home)
        .ok_or_else(|| CliError::said(Cause::App, format!("{primary} has no task on {serial}")))?;
    adb.move_to_side_stage(serial, task.task_id, true)
        .await
        .map_err(CliError::adb)?;
    let wanted =
        |s: &Stacks| split_pair(s).filter(|(a, b)| a.package == primary && b.package == other);
    // sent from here on: what does not read as asked is said, not failed
    let not_split = |not: Unverified| {
        println!("split on {serial}: {primary} | {other} was asked for");
        Ok(Said::not_split(result::unsplit(), not))
    };
    let mut now = match settle(&adb, serial, |s| wanted(s).is_some()).await? {
        Ok(now) => now,
        Err(looks) => return not_split(did_not_split(serial, primary, &other, &looks)),
    };
    if let Some(ratio) = args.ratio {
        now = match drag_divider(&adb, serial, &now, ratio).await? {
            Ok(now) => now,
            Err(not) => return not_split(not),
        };
    }
    let Some((a, b)) = wanted(&now) else {
        return not_split(no_longer_split(serial, &now));
    };
    let screen = now.screen.unwrap_or(a.bounds);
    let dp = Dp::of(&adb, serial).await?;
    let (first, second) = sides(&screen);
    println!(
        "split on {serial}: {} {first} {} | {} {second} {}",
        a.package,
        dp.size(&a.bounds),
        b.package,
        dp.size(&b.bounds)
    );
    let got = share(&a.bounds, &screen);
    Ok(Said {
        before: result::unsplit(),
        after: Some(result::split(&a.package, &b.package, got)),
        verified: share_said(got, args.ratio),
    })
}

fn did_not_split(serial: &str, primary: &str, other: &str, looks: &LastLooks) -> Unverified {
    looks.judged(|at| {
        let read = match at {
            AtDeadline::Same | AtDeadline::OneLook => String::new(),
            AtDeadline::Changed(older) => format!(
                " (it reads {})",
                looked::at_two_looks(in_words(older), in_words(&looks.last))
            ),
        };
        format!(
            "{serial} did not split into {primary} | {other}{read}: Android 12L or later with a \
             large screen is needed, and both apps must be resizable"
        )
    })
}

/// Said of a divider that came to rest, so of two looks that read the same.
fn no_longer_split(serial: &str, now: &Stacks) -> Unverified {
    Unverified::differs(
        Cause::Device,
        arrangement(now),
        format!(
            "{serial} is no longer split as asked: it reads {}",
            in_words(now)
        ),
    )
}

fn share_said(got: f64, asked: Option<f64>) -> Verified {
    match asked {
        Some(ratio) if (got - ratio).abs() > RATIO_SLACK => Verified::differs(
            Cause::Device,
            ReadValue::of(json!({"primaryShare": (got * 100.0).round() / 100.0})),
            format!(
                "the divider stopped at {got:.2} of the screen, not {ratio:.2}: this \
                 device lets it stop only at certain points (1/3, 1/2 and 2/3 on a \
                 stock tablet); the screen is left split as printed above"
            ),
        ),
        Some(_) | None => Verified::read_as_asked(&got),
    }
}

/// The app in front, when it is one that can share the screen with
/// `primary`.
fn front_app(stacks: &Stacks, primary: &str) -> Option<String> {
    stacks
        .tasks
        .iter()
        .find(|t| t.visible)
        .filter(|t| !t.home && t.package != primary)
        .map(|t| t.package.clone())
}

/// The primary's share of the screen, across the divider.
fn share(primary: &Bounds, screen: &Bounds) -> f64 {
    if side_by_side(screen, primary) {
        f64::from(primary.width()) / f64::from(screen.width())
    } else {
        f64::from(primary.height()) / f64::from(screen.height())
    }
}

/// A split whose first app spans the screen's height sits side by side.
fn side_by_side(screen: &Bounds, first: &Bounds) -> bool {
    first.height() == screen.height()
}

fn sides(screen: &Bounds) -> (&'static str, &'static str) {
    if screen.width() >= screen.height() {
        ("left", "right")
    } else {
        ("top", "bottom")
    }
}

/// From the middle of the divider to where it goes for `ratio`: across
/// the screen when the apps sit side by side, down it when one is on top.
/// The divider's handle is at the middle of its length.
fn divider_path(a: &Bounds, b: &Bounds, screen: &Bounds, ratio: f64) -> ((i32, i32), (i32, i32)) {
    // rounding to whole pixels is the point of the cast
    #[allow(
        clippy::cast_possible_truncation,
        reason = "The rounded split position is a whole screen pixel"
    )]
    let at = |start: i32, len: i32| start + (ratio * f64::from(len)).round() as i32;
    if side_by_side(screen, a) {
        let y = (screen.top + screen.bottom) / 2;
        (
            ((a.right + b.left) / 2, y),
            (at(screen.left, screen.width()), y),
        )
    } else {
        let x = (screen.left + screen.right) / 2;
        (
            (x, (a.bottom + b.top) / 2),
            (x, at(screen.top, screen.height())),
        )
    }
}

async fn drag_divider(
    adb: &AdbClient,
    serial: &str,
    now: &Stacks,
    ratio: f64,
) -> Result<Result<Stacks, Unverified>, CliError> {
    let ((a, b), screen) = split_pair(now)
        .zip(now.screen)
        .ok_or_else(|| CliError::said(Cause::Device, format!("{serial} is no longer split")))?;
    let started = Instant::now();
    loop {
        let ready = adb
            .divider_takes_touch(serial)
            .await
            .map_err(CliError::adb)?;
        if ready {
            break;
        }
        if started.elapsed() >= SETTLE_WITHIN {
            let why = format!(
                "the divider on {serial} took no touch within {}s of the split \
                 (`dumpsys input` lists no touchable region for it)",
                SETTLE_WITHIN.as_secs()
            );
            return Err(CliError::said(Cause::Device, why));
        }
        tokio::time::sleep(POLL).await;
    }
    let (from, to) = divider_path(&a.bounds, &b.bounds, &screen, ratio);
    // slow enough that the divider follows the finger rather than a fling
    adb.drag_touch(serial, from, to, 1200)
        .await
        .map_err(CliError::adb)?;
    let first = stacks(adb, serial).await?;
    came_to_rest(serial, first, || stacks(adb, serial), SETTLE_WITHIN).await
}

async fn stacks(adb: &AdbClient, serial: &str) -> Result<Stacks, CliError> {
    let s = adb.stacks(serial).await.map_err(CliError::adb)?;
    if s.screen.is_none() {
        let why = format!(
            "`am stack list` on {serial} names no launcher task, so the screen's size is unknown"
        );
        return Err(CliError::said(Cause::Device, why));
    }
    Ok(s)
}

/// Pixels to density-independent pixels.
struct Dp(u32);

impl Dp {
    async fn of(adb: &AdbClient, serial: &str) -> Result<Self, CliError> {
        adb.density(serial)
            .await
            .map_err(CliError::adb)?
            .map(Dp)
            .ok_or_else(|| {
                // adb answered and the answer has no density smix can read
                CliError::said(
                    Cause::Smix,
                    format!("`wm density` on {serial} names no density"),
                )
            })
    }

    fn size(&self, b: &Bounds) -> String {
        let dp = |px: i32| i64::from(px) * 160 / i64::from(self.0);
        format!("{}x{}dp", dp(b.width()), dp(b.height()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
        Bounds {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_divider_is_dragged_from_its_middle_across_the_split() {
        let wide = b(0, 0, 2560, 1600);
        let (from, to) = divider_path(
            &b(0, 0, 1270, 1600),
            &b(1290, 0, 2560, 1600),
            &wide,
            1.0 / 3.0,
        );
        assert_eq!((from, to), ((1280, 800), (853, 800)));
        // upright: one app on top, the divider goes down the screen
        let tall = b(0, 0, 1600, 2560);
        let (from, to) = divider_path(
            &b(0, 0, 1600, 1270),
            &b(0, 1290, 1600, 2560),
            &tall,
            2.0 / 3.0,
        );
        assert_eq!((from, to), ((800, 1280), (800, 1707)));
    }

    #[test]
    fn the_share_is_read_across_the_divider() {
        let wide = b(0, 0, 2560, 1600);
        assert!((share(&b(0, 0, 834, 1600), &wide) - 0.326).abs() < 0.001);
        let tall = b(0, 0, 1600, 2560);
        assert!((share(&b(0, 0, 1600, 1270), &tall) - 0.496).abs() < 0.001);
    }

    #[test]
    fn a_ratio_is_strictly_between_zero_and_one() {
        assert_eq!(parse_ratio("0.33"), Ok(0.33));
        assert!(parse_ratio("0").is_err());
        assert!(parse_ratio("1").is_err());
        assert!(parse_ratio("half").is_err());
    }

    #[test]
    fn only_an_app_in_front_shares_the_screen() {
        let t = |pkg: &str, visible: bool, home: bool| smix_adb::StackTask {
            task_id: 1,
            package: pkg.into(),
            bounds: b(0, 0, 10, 10),
            visible,
            home,
        };
        let s = |tasks| Stacks {
            screen: Some(b(0, 0, 10, 10)),
            tasks,
        };
        assert_eq!(
            front_app(&s(vec![t("a.b", true, false)]), "x.y"),
            Some("a.b".into())
        );
        assert_eq!(front_app(&s(vec![t("x.y", true, false)]), "x.y"), None);
        assert_eq!(front_app(&s(vec![t("launcher", true, true)]), "x.y"), None);
        assert_eq!(front_app(&s(vec![]), "x.y"), None);
    }

    #[test]
    fn dp_is_pixels_at_160_per_inch() {
        assert_eq!(Dp(320).size(&b(0, 0, 834, 1600)), "417x800dp");
    }

    #[test]
    fn split_mismatches_keep_the_observed_values() {
        let unsplit = || settle::tests::screen(vec![settle::tests::task(1, "app.a", 0, 1000)]);
        let looks = LastLooks {
            last: unsplit(),
            previous: Some(unsplit()),
        };
        let not_split = || ReadValue::of(json!({"split": false}));
        let cases = [
            (
                did_not_split("serial", "app.a", "app.b", &looks),
                not_split(),
            ),
            (no_longer_split("serial", &unsplit()), not_split()),
            (
                share_said(0.33, Some(0.5)).split().unwrap_err(),
                ReadValue::of(json!({"primaryShare": 0.33})),
            ),
        ];
        let mut checked = 0;
        for (not, read) in cases {
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 3);
    }

    #[test]
    fn a_screen_no_longer_split_fails_the_split() {
        let unsplit = settle::tests::screen(vec![settle::tests::task(1, "app.a", 0, 1000)]);
        let not = no_longer_split("serial", &unsplit);
        crate::outcome::held::result_fails_on_what_it_read(
            crate::outcome::changes::SIM_SPLIT.done(None, not.into()),
            "sim split",
        );
    }
}
