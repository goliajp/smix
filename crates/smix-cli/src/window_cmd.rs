//! `smix window-size <W>x<H>` — an app's desktop window resized, then read
//! back.

use smix_driver::Platform;
use smix_input::WindowSize;

use crate::act::driver_for;
use crate::outcome::{Verified, changes, fields};
use crate::platform::RunPlatform;
use crate::runner_target::{acted_on, runner_client};

/// What the command line said, before anything is resolved.
#[derive(clap::Args, Debug)]
pub struct WindowSizeArgs {
    /// Width by height in dp, caption bar included: `1024x768`; or a named
    /// size, `compact` (412x800), `medium` (700x800) or `expanded` (1024x768).
    pub size: WindowSize,
    /// The app whose window to resize; the app in front when left out.
    #[arg(long)]
    pub app: Option<String>,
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

pub async fn cmd_window_size(
    args: WindowSizeArgs,
    port: u16,
    platform: Platform,
) -> Result<(), crate::act::ActError> {
    let app = args.app.as_deref();
    // the trait's resize drops the runner's own comparison, made in pixels
    let resized = match platform {
        Platform::Android => {
            let d = smix_driver::AndroidDriver::new(runner_client(port));
            d.set_window_size_judged(app, args.size).await
        }
        Platform::Ios => {
            let d = driver_for(platform, port);
            let set = d.set_window_size(app, args.size).await;
            set.map(|got| (got, None))
        }
    };
    let (got, same_px) = resized.map_err(crate::crown_cmd::bare_prompt)?;
    println!("window reads back at {got}");
    // a window the app or the system kept at another size was still resized
    let verified = read_back(&got, args.size.read_back(got), same_px);
    changes::WINDOW_SIZE
        .done(acted_on(), verified)
        .after(&fields!({ "widthDp": got.width_dp, "heightDp": got.height_dp }))
        .print();
    Ok(())
}

/// The host's comparison in dp and the runner's in pixels: two sizes that
/// round to the same dp can differ, so the dp alone do not verify.
fn read_back<Size>(got: &Size, same_dp: Result<(), String>, same_px: Option<bool>) -> Verified {
    match (same_dp, same_px) {
        (Err(why), _) => Verified::No(why),
        (Ok(()), Some(true)) => Verified::read_as_asked(got),
        (Ok(()), Some(false)) => Verified::No(
            "the window reads back at the size asked for in dp, and the runner, which \
             compares in pixels, found it at another size"
                .into(),
        ),
        (Ok(()), None) => Verified::No(
            "the runner did not say whether the window it read is, in pixels, the size it set"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_verified_only_when_dp_and_pixels_both_agree() {
        assert_eq!(
            read_back(&(800, 600), Ok(()), Some(true)),
            Verified::read_in_a_test()
        );
        let cases = [
            (
                Err("reads back at 800x600".to_string()),
                Some(true),
                "800x600",
            ),
            (Err("reads back at 800x600".to_string()), None, "800x600"),
            (Ok(()), Some(false), "pixels"),
            (Ok(()), None, "did not say"),
        ];
        for (same_dp, same_px, part) in cases {
            match read_back(&(800, 600), same_dp, same_px) {
                Verified::No(why) => assert!(why.contains(part), "{why}"),
                Verified::Yes(_) => panic!("verified with {same_px:?}, expected `{part}`"),
            }
        }
    }
}
