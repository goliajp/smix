//! `smix swipe --direction <direction>` / `smix swipe --from X,Y --to X,Y` — one swipe.

use smix_driver::Platform;

use crate::act;
use crate::platform::RunPlatform;

/// What the command line said, before anything is resolved.
#[derive(clap::Args, Debug)]
pub struct SwipeArgs {
    /// The way the finger moves: `up` / `down` / `left` / `right`.
    /// Leave it out when giving `--from` and `--to`.
    #[arg(long)]
    pub direction: Option<String>,
    /// Where the finger starts, as `X%,Y%` or `X,Y` in 0..1 —
    /// the authorised coordinate escape hatch (§9 #3), for screens
    /// with nothing nameable to swipe between. Requires `--to`.
    #[arg(long = "from")]
    pub from_point: Option<String>,
    /// Where the finger ends, same form as `--from`.
    #[arg(long = "to")]
    pub to_point: Option<String>,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub platform: Option<RunPlatform>,
}

pub async fn cmd_swipe(
    args: SwipeArgs,
    port: u16,
    platform: Platform,
) -> Result<(), act::ActError> {
    // the command line asks for something a swipe is not
    let asked_wrong = |message: &str| act::ActError::Said {
        cause: smix_error::Cause::Flow,
        message: message.to_string(),
    };
    // Two ways in, and saying which was meant is the caller's job: a swipe
    // given both a direction and a pair of points has two answers, and
    // picking one silently is how a flow ends up doing something nobody
    // asked for.
    match (args.direction, args.from_point, args.to_point) {
        (Some(d), None, None) => act::cmd_swipe(d, port, platform).await,
        (None, Some(from), Some(to)) => act::cmd_swipe_between(&from, &to, port, platform).await,
        (None, None, None) => Err(asked_wrong(
            "swipe needs either `--direction` (`up` / `down` / `left` / `right`) or both \
             `--from` and `--to`",
        )),
        (None, Some(_), None) | (None, None, Some(_)) => Err(asked_wrong(
            "a coordinate swipe needs both ends: give `--from` and `--to`",
        )),
        (Some(_), _, _) => Err(asked_wrong(
            "swipe takes `--direction` or a `--from`/`--to` pair, not both",
        )),
    }
}

/// A swipe's failure as the command line reads it: a television's refusal
/// names the `smix press-key` to run instead.
pub(crate) fn refused(
    e: smix_sdk::ExpectationFailure,
    from: (f64, f64),
    to: (f64, f64),
) -> act::ActError {
    use smix_driver::tv_swipe::{SwipeEntry, swipe_failure_for};
    act::ActError::line(swipe_failure_for(e, SwipeEntry::CommandLine, from, to))
}
