//! `smix window-size <W>x<H>` — an app's desktop window resized, then read
//! back.

use smix_driver::Platform;
use smix_error::Cause;
use smix_input::WindowSize;
use smix_runner_wire::ReadValue;

use crate::act::driver_for;
use crate::outcome::read_once::ReadOnceAt;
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
    let verified = read_back(
        &got,
        args.size.read_back(got),
        same_px,
        ReadValue::of(serde_json::json!({ "widthDp": got.width_dp, "heightDp": got.height_dp })),
    );
    sized(acted_on(), platform, got, verified).print();
    Ok(())
}

/// The result of a resize, with the size the window read back at.
fn sized(
    device: Option<crate::outcome::Device>,
    platform: Platform,
    got: WindowSize,
    verified: Verified,
) -> crate::outcome::Outcome {
    changes::WINDOW_SIZE
        .done(device, verified)
        .read_at_on(ReadOnceAt::WindowSize, platform)
        .after(&fields!({ "widthDp": got.width_dp, "heightDp": got.height_dp }))
}

/// The host's comparison in dp and the runner's in pixels: two sizes that
/// round to the same dp can differ, so the dp alone do not verify.
fn read_back<Size>(
    got: &Size,
    same_dp: Result<(), String>,
    same_px: Option<bool>,
    read: ReadValue,
) -> Verified {
    match (same_dp, same_px) {
        (Err(why), _) => Verified::differs(Cause::Device, read, why),
        (Ok(()), Some(true)) => Verified::read_as_asked(got),
        (Ok(()), Some(false)) => Verified::differs(
            Cause::Device,
            read,
            "the window reads back at the size asked for in dp, and the runner, which \
             compares in pixels, found it at another size",
        ),
        (Ok(()), None) => Verified::unread(
            "the runner did not say whether the window it read is, in pixels, the size it set",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::ReadOutcome;

    /// Every named size, read back as asked, at another size or with no
    /// area, beside each thing the runner says of the pixels, on every
    /// kind of device and on one no registry names.
    #[test]
    fn every_resize_ends_in_a_result_whatever_the_window_read_back_at() {
        use crate::outcome::held::{devices, held};
        let nothing = WindowSize {
            width_dp: 0,
            height_dp: 0,
        };
        let (mut built, mut as_asked) = (0, 0);
        for device in devices().into_iter().map(Some).chain([None]) {
            for (name, asked) in smix_input::WINDOW_PRESETS {
                let other = WindowSize {
                    width_dp: asked.width_dp + 1,
                    height_dp: asked.height_dp,
                };
                for got in [asked, other, nothing] {
                    for same_px in [Some(true), Some(false), None] {
                        let yes = got == asked && same_px == Some(true);
                        let at = format!("{device:?} {name} read {got} px={same_px:?}");
                        let device = device.clone();
                        held("window-size", yes, &at, || {
                            let verified = read_back(
                                &got,
                                asked.read_back(got),
                                same_px,
                                ReadValue::of(
                                    serde_json::json!({ "widthDp": got.width_dp, "heightDp": got.height_dp }),
                                ),
                            );
                            sized(device, Platform::Android, got, verified)
                        });
                        built += 1;
                        as_asked += usize::from(yes);
                    }
                }
            }
        }
        let presets = smix_input::WINDOW_PRESETS.len();
        assert_eq!(presets, 3);
        assert_eq!(built, 5 * presets * 3 * 3);
        assert_eq!(as_asked, 5 * presets);
    }

    #[test]
    fn a_window_is_verified_only_when_dp_and_pixels_both_agree() {
        let read = ReadValue::of(serde_json::json!({ "widthDp": 800, "heightDp": 600 }));
        assert_eq!(
            read_back(&(800, 600), Ok(()), Some(true), read.clone()),
            Verified::read_in_a_test()
        );
        let cases = [
            (
                Err("reads back at 800x600".to_string()),
                Some(true),
                "800x600",
                ReadOutcome::Differs,
            ),
            (
                Err("reads back at 800x600".to_string()),
                None,
                "800x600",
                ReadOutcome::Differs,
            ),
            (Ok(()), Some(false), "pixels", ReadOutcome::Differs),
            (Ok(()), None, "did not say", ReadOutcome::Unread),
        ];
        for (same_dp, same_px, part, outcome) in cases {
            let compares_in_pixels = same_dp.is_ok() && same_px == Some(false);
            let said = read_back(&(800, 600), same_dp, same_px, read.clone());
            assert_eq!(said.read_outcome(), outcome);
            let why = said
                .why()
                .unwrap_or_else(|| panic!("verified with {same_px:?}, expected `{part}`"));
            assert!(why.contains(part), "{why}");
            if compares_in_pixels {
                let words: Vec<_> = why.split(|ch: char| !ch.is_ascii_alphanumeric()).collect();
                assert!(!words.contains(&"app"), "{why}");
                assert!(
                    !words.windows(2).any(|words| words == ["the", "app"]),
                    "{why}"
                );
                assert!(words.contains(&"size") || words.contains(&"dp"), "{why}");
            }
            let not = said.split().expect_err("an unverified window size");
            if outcome == ReadOutcome::Differs {
                assert_eq!(not.whose(), Some(Cause::Device));
                assert_eq!(not.read(), Some(&read));
            }
        }
    }
}
