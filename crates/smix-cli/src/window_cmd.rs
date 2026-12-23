//! `smix window-size <W>x<H>` — an app's desktop window resized, then read
//! back.

use smix_driver::looked::{AtDeadline, Unverified};
use smix_driver::{Earlier, Platform, Resized};
use smix_error::Cause;
use smix_input::WindowSize;
use smix_runner_wire::ReadValue;

use crate::act::driver_for;
use crate::outcome::looked;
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
            set.map(|got| Resized {
                got,
                same_px: None,
                previous: None,
            })
        }
    };
    let read = resized.map_err(crate::crown_cmd::bare_prompt)?;
    let got = read.got;
    println!("window reads back at {got}");
    // a window the app or the system kept at another size was still resized
    let verified = read_back(read, args.size.read_back(got));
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

fn size_read(size: &WindowSize) -> ReadValue {
    ReadValue::of(serde_json::json!({ "widthDp": size.width_dp, "heightDp": size.height_dp }))
}

/// The host's comparison in dp and the runner's in pixels: two sizes that
/// round to the same dp can differ, so the dp alone do not verify. A window
/// the runner did not find staying at the size it set is held to the last
/// two looks the runner made.
fn read_back(read: Resized, same_dp: Result<(), String>) -> Verified {
    let Resized {
        got,
        same_px,
        previous,
    } = read;
    let why = match (same_dp, same_px) {
        // the runner read the window staying where it set it
        (Err(why), Some(true)) => return Verified::differs(Cause::Device, size_read(&got), why),
        (Ok(()), Some(true)) => return Verified::read_as_asked(&got),
        (Ok(()), None) => {
            return Verified::unread(
                "the runner did not say whether the window it read is, in pixels, the size it set",
            );
        }
        (Err(why), _) => why,
        (Ok(()), Some(false)) => "the window reads back at the size asked for in dp, and the \
                                  runner, which compares in pixels, found it at another size"
            .to_owned(),
    };
    let same_bounds = previous.is_some_and(|earlier| earlier.same_bounds);
    let previous = previous.map(|Earlier { size, .. }| size);
    let words = |at: AtDeadline<'_, WindowSize>| match at {
        AtDeadline::Same | AtDeadline::OneLook => why.clone(),
        // the runner says only whether the bounds were the same, not what they were
        AtDeadline::Changed(older) if *older == got => format!(
            "{why}; at its last two looks the runner read the window at two pixel bounds that \
             both round to {got}"
        ),
        AtDeadline::Changed(older) => format!(
            "{why}; the runner read the window {}",
            looked::at_two_looks(older, got)
        ),
    };
    Unverified::at_the_deadline(
        (&got, previous.as_ref()),
        Cause::Device,
        size_read,
        words,
        |_, _| same_bounds,
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::ReadOutcome;

    const fn size(width_dp: u32, height_dp: u32) -> WindowSize {
        WindowSize {
            width_dp,
            height_dp,
        }
    }

    fn earlier(size: WindowSize, same_bounds: bool) -> Option<Earlier> {
        Some(Earlier { size, same_bounds })
    }

    /// Every named size, read back as asked, at another size or with no
    /// area, beside each thing the runner says of the pixels and of the
    /// look before, on every kind of device and on one no registry names.
    #[test]
    fn every_resize_ends_in_a_result_whatever_the_window_read_back_at() {
        use crate::outcome::held::{devices, held};
        let nothing = size(0, 0);
        let (mut built, mut as_asked) = (0, 0);
        for device in devices().into_iter().map(Some).chain([None]) {
            for (name, asked) in smix_input::WINDOW_PRESETS {
                let other = size(asked.width_dp + 1, asked.height_dp);
                for got in [asked, other, nothing] {
                    for same_px in [Some(true), Some(false), None] {
                        for previous in [None, earlier(got, true), earlier(asked, false)] {
                            let yes = got == asked && same_px == Some(true);
                            let at =
                                format!("{device:?} {name} read {got} px={same_px:?} {previous:?}");
                            let device = device.clone();
                            held("window-size", yes, &at, || {
                                let read = Resized {
                                    got,
                                    same_px,
                                    previous,
                                };
                                let verified = read_back(read, asked.read_back(got));
                                sized(device, Platform::Android, got, verified)
                            });
                            built += 1;
                            as_asked += usize::from(yes);
                        }
                    }
                }
            }
        }
        let presets = smix_input::WINDOW_PRESETS.len();
        assert_eq!(presets, 3);
        assert_eq!(built, 5 * presets * 3 * 3 * 3);
        assert_eq!(as_asked, 5 * presets * 3);
    }

    #[test]
    fn a_window_is_verified_only_when_dp_and_pixels_both_agree() {
        let asked = size(800, 600);
        let got = |got, same_px, previous| {
            read_back(
                Resized {
                    got,
                    same_px,
                    previous,
                },
                asked.read_back(got),
            )
        };
        assert_eq!(got(asked, Some(true), None), Verified::read_in_a_test());
        let other = size(640, 480);
        let cases = [
            (other, Some(true), None, "640x480", ReadOutcome::Differs),
            (
                other,
                Some(false),
                earlier(other, true),
                "640x480",
                ReadOutcome::Differs,
            ),
            (
                asked,
                Some(false),
                earlier(asked, true),
                "pixels",
                ReadOutcome::Differs,
            ),
            (asked, None, None, "did not say", ReadOutcome::Unread),
        ];
        let mut checked = 0;
        for (read, same_px, previous, part, outcome) in cases {
            let said = got(read, same_px, previous);
            assert_eq!(said.read_outcome(), outcome, "{said:?}");
            let why = said
                .why()
                .unwrap_or_else(|| panic!("verified with {same_px:?}, expected `{part}`"));
            assert!(why.contains(part), "{why}");
            if read == asked && same_px == Some(false) {
                let words: Vec<_> = why.split(|ch: char| !ch.is_ascii_alphanumeric()).collect();
                assert!(!words.contains(&"app"), "{why}");
                assert!(words.contains(&"size") || words.contains(&"dp"), "{why}");
            }
            let not = said.split().expect_err("an unverified window size");
            if outcome == ReadOutcome::Differs {
                assert_eq!(not.whose(), Some(Cause::Device));
                assert_eq!(not.read(), Some(&size_read(&read)));
            }
            checked += 1;
        }
        assert_eq!(checked, 4);
    }

    /// A window the runner did not find staying is held to its last two
    /// looks: two sizes, or two bounds that round to one size, are a window
    /// still changing, and a runner that does not say the earlier look is
    /// not judged.
    #[test]
    fn a_window_read_two_ways_at_the_runner_s_last_two_looks_is_not_judged() {
        let asked = size(800, 600);
        let other = size(640, 480);
        let not = |got, previous| {
            read_back(
                Resized {
                    got,
                    same_px: Some(false),
                    previous,
                },
                asked.read_back(got),
            )
        };
        let turning = not(other, earlier(size(700, 500), false));
        assert_eq!(turning.read_outcome(), ReadOutcome::Unread);
        assert_eq!(
            turning.last_reads(),
            Some(&[size_read(&size(700, 500)), size_read(&other)])
        );
        assert!(
            turning.why().is_some_and(|why| why.ends_with(
                "the runner read the window 700x500 dp at one look and 640x480 dp at the next"
            )),
            "{turning:?}"
        );
        let mut checked = 0;
        for (got, previous) in [
            (asked, earlier(asked, false)),
            (other, earlier(other, false)),
            (other, None),
            (asked, None),
        ] {
            let said = not(got, previous);
            assert_eq!(said.read_outcome(), ReadOutcome::Unread, "{said:?}");
            checked += 1;
        }
        assert_eq!(checked, 4);
        let rounded = not(asked, earlier(asked, false));
        assert_eq!(
            rounded.why(),
            Some(
                "the window reads back at the size asked for in dp, and the runner, which \
                 compares in pixels, found it at another size; at its last two looks the runner \
                 read the window at two pixel bounds that both round to 800x600 dp"
            )
        );
    }
}
