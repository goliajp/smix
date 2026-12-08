//! `smix sim split`: two apps side by side on an emulator, at a chosen
//! share of the screen, and back to one.

use std::time::{Duration, Instant};

use smix_adb::{AdbClient, Bounds, StackTask, Stacks, split_pair};
use smix_sdk::device_control::DeviceControl;

use crate::CliError;

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct SplitArgs {
    /// Which emulator, by serial or registry alias.
    pub device: String,
    /// The app on the left (top when the screen is upright): its package.
    /// It is launched if it is not running.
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

fn fail(s: impl Into<String>) -> CliError {
    CliError::Other(s.into())
}

/// Arranging the screen moves every app on it, so it holds the lease.
pub async fn run(args: SplitArgs) -> Result<(), CliError> {
    let serial = crate::resolve_android_serial(&args.device)?;
    let kind = crate::device_kind_of(&args.device);
    crate::device_for::holding(kind, &serial, split(&args, &serial)).await
}

async fn split(args: &SplitArgs, serial: &str) -> Result<(), CliError> {
    let adb = AdbClient::new();
    if args.exit {
        return leave(&adb, serial, args.keep.as_deref()).await;
    }
    let primary = args.primary.as_deref().unwrap_or_default();
    let before = stacks(&adb, serial).await?;
    if let Some((a, b)) = split_pair(&before) {
        return Err(fail(format!(
            "{serial} is already split ({} | {}); `smix sim split {} --exit` first",
            a.package, b.package, args.device
        )));
    }
    let control = smix_sdk::android_device::AndroidDeviceControl::new();
    let launch = |pkg: String| {
        let (control, serial) = (&control, serial);
        async move {
            control
                .launch(serial, &pkg)
                .await
                .map_err(|e| fail(format!("could not launch {pkg}: {e}")))
        }
    };
    let other = match &args.secondary {
        Some(pkg) => {
            launch(pkg.clone()).await?;
            pkg.clone()
        }
        None => front_app(&before, primary).ok_or_else(|| {
            fail(format!(
                "nothing in front of {serial} to share the screen with {primary}: \
                 name it with --secondary"
            ))
        })?,
    };
    launch(primary.to_string()).await?;
    let task = stacks(&adb, serial)
        .await?
        .tasks
        .into_iter()
        .find(|t| t.package == primary && !t.home)
        .ok_or_else(|| fail(format!("{primary} has no task on {serial}")))?;
    adb.move_to_side_stage(serial, task.task_id, true)
        .await
        .map_err(|e| fail(e.to_string()))?;
    let wanted =
        |s: &Stacks| split_pair(s).filter(|(a, b)| a.package == primary && b.package == other);
    let mut now = settle(&adb, serial, |s| wanted(s).is_some())
        .await?
        .ok_or_else(|| {
            fail(format!(
                "{serial} did not split into {primary} | {other}: Android 12L or later \
                 with a large screen is needed, and both apps must be resizable"
            ))
        })?;
    if let Some(ratio) = args.ratio {
        now = drag_divider(&adb, serial, &now, ratio).await?;
    }
    let (a, b) = wanted(&now).ok_or_else(|| fail(format!("{serial} is no longer split")))?;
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
    if let Some(ratio) = args.ratio {
        let got = share(&a.bounds, &screen);
        if (got - ratio).abs() > RATIO_SLACK {
            return Err(fail(format!(
                "the divider stopped at {got:.2} of the screen, not {ratio:.2}: this \
                 device lets it stop only at certain points (1/3, 1/2 and 2/3 on a \
                 stock tablet); the screen is left split as printed above"
            )));
        }
    }
    Ok(())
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
) -> Result<Stacks, CliError> {
    let ((a, b), screen) = split_pair(now)
        .zip(now.screen)
        .ok_or_else(|| fail(format!("{serial} is no longer split")))?;
    let started = Instant::now();
    loop {
        let ready = adb
            .divider_takes_touch(serial)
            .await
            .map_err(|e| fail(e.to_string()))?;
        if ready {
            break;
        }
        if started.elapsed() >= SETTLE_WITHIN {
            return Err(fail(format!(
                "the divider on {serial} took no touch within {}s of the split \
                 (`dumpsys input` lists no touchable region for it)",
                SETTLE_WITHIN.as_secs()
            )));
        }
        tokio::time::sleep(POLL).await;
    }
    let (from, to) = divider_path(&a.bounds, &b.bounds, &screen, ratio);
    // slow enough that the divider follows the finger rather than a fling
    adb.drag_touch(serial, from, to, 1200)
        .await
        .map_err(|e| fail(e.to_string()))?;
    let mut last = stacks(adb, serial).await?;
    let started = Instant::now();
    while started.elapsed() < SETTLE_WITHIN {
        tokio::time::sleep(POLL).await;
        let next = stacks(adb, serial).await?;
        if split_pair(&next) == split_pair(&last) {
            return Ok(next);
        }
        last = next;
    }
    Err(fail(format!(
        "the divider on {serial} was still moving {}s after the drag",
        SETTLE_WITHIN.as_secs()
    )))
}

const SETTLE_WITHIN: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(300);

/// Read the tasks until `done` holds, or `None` when it does not within
/// [`SETTLE_WITHIN`].
async fn settle(
    adb: &AdbClient,
    serial: &str,
    done: impl Fn(&Stacks) -> bool,
) -> Result<Option<Stacks>, CliError> {
    let started = Instant::now();
    loop {
        let now = stacks(adb, serial).await?;
        if done(&now) {
            return Ok(Some(now));
        }
        if started.elapsed() >= SETTLE_WITHIN {
            return Ok(None);
        }
        tokio::time::sleep(POLL).await;
    }
}

async fn stacks(adb: &AdbClient, serial: &str) -> Result<Stacks, CliError> {
    let s = adb.stacks(serial).await.map_err(|e| fail(e.to_string()))?;
    if s.screen.is_none() {
        return Err(fail(format!(
            "`am stack list` on {serial} names no launcher task, so the screen's size is unknown"
        )));
    }
    Ok(s)
}

async fn leave(adb: &AdbClient, serial: &str, keep: Option<&str>) -> Result<(), CliError> {
    let (a, b) = split_pair(&stacks(adb, serial).await?)
        .ok_or_else(|| fail(format!("{serial} is not in split screen")))?;
    let kept: StackTask = match keep {
        None => a,
        Some(pkg) if a.package == pkg => a,
        Some(pkg) if b.package == pkg => b,
        Some(pkg) => {
            return Err(fail(format!(
                "{pkg} is not one of the two apps split on {serial} ({} | {})",
                a.package, b.package
            )));
        }
    };
    adb.exit_split_screen(serial, kept.task_id)
        .await
        .map_err(|e| fail(e.to_string()))?;
    let filled = |s: &Stacks| {
        split_pair(s).is_none()
            && s.tasks
                .iter()
                .any(|t| t.task_id == kept.task_id && t.visible && Some(t.bounds) == s.screen)
    };
    let pkg = &kept.package;
    let not_left = || fail(format!("{serial} is still split, {pkg} not filling it"));
    settle(adb, serial, filled).await?.ok_or_else(not_left)?;
    println!("split ended on {serial}: {pkg} fills the screen");
    Ok(())
}

/// Pixels to density-independent pixels.
struct Dp(u32);

impl Dp {
    async fn of(adb: &AdbClient, serial: &str) -> Result<Self, CliError> {
        adb.density(serial)
            .await
            .map_err(|e| fail(e.to_string()))?
            .map(Dp)
            .ok_or_else(|| fail(format!("`wm density` on {serial} names no density")))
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
        let t = |pkg: &str, visible: bool, home: bool| StackTask {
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
}
