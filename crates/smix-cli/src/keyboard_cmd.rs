//! `smix sim keyboard --device <device> [keys…]` — press keys on a simulator's
//! hardware keyboard, or switch Full Keyboard Access.

use crate::outcome::{Device, Outcome, Verified, changes, fields};
use crate::runner_target::refuse_beside_a_runner;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;
use smix_simctl::keyboard::{Chord, press};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct KeyboardArgs {
    /// Which simulator, by UDID or registry alias.
    #[arg(long)]
    pub device: String,
    /// Keys to press, one after another: `tab shift+tab down space return
    /// escape`, letters, digits, f1–f12, and ctrl/shift/alt/cmd with `+`.
    /// It sends keys; it does not connect a hardware keyboard (`smix sim
    /// settings --device <udid> hardware-keyboard=on` does). Left out, print
    /// whether Full Keyboard Access is on.
    pub keys: Vec<Chord>,
    /// Switch Full Keyboard Access, which is what lets Tab, the arrows and
    /// Space reach controls that are not text fields. On needs a reboot to
    /// take effect; off does not.
    #[arg(long, value_parser = crate::parse_on_off, conflicts_with = "keys")]
    pub full_access: Option<bool>,
    /// Shut the simulator down and boot it back up after writing
    /// `--full-access`.
    #[arg(long, requires = "full_access")]
    pub reboot: bool,
}

pub async fn run(simctl: &SimctlClient, args: KeyboardArgs) -> Result<(), crate::CliError> {
    let udid = crate::resolve_device(&args.device)?;
    let device = Some(Device {
        id: udid.clone(),
        kind: crate::device_kind_of(&args.device),
    });
    if let Some(on) = args.full_access {
        if args.reboot {
            refuse_beside_a_runner(&udid, "a reboot would kill it")?;
        }
        simctl.set_full_keyboard_access(&udid, on).await?;
        let word = if on { "on" } else { "off" };
        if args.reboot {
            simctl.shutdown(&udid).await?;
            simctl.boot(&udid).await?;
            println!("keyboard: {udid} full keyboard access {word} (rebooted)");
        } else if on {
            println!(
                "keyboard: {udid} full keyboard access written on — it takes effect at the next boot (`--reboot` does it now)"
            );
        } else {
            println!("keyboard: {udid} full keyboard access {word}");
        }
        let read = simctl.full_keyboard_access(&udid).await;
        full_access_said(device, on, args.reboot, read).print();
        return Ok(());
    }
    let on = simctl.full_keyboard_access(&udid).await?;
    let state = if on { "on" } else { "off" };
    if args.keys.is_empty() {
        println!("keyboard: {udid} full keyboard access {state}");
        return Ok(());
    }
    let runner = crate::runner_target::recorded_runner_port(&udid)?;
    if let Some(why) = keys_refused(&udid, on, runner) {
        // the simulator's own setting and its runner refuse the keys together
        return Err(crate::CliError::said(smix_error::Cause::Device, why));
    }
    press(&udid, &args.keys)
        .await
        .map_err(crate::CliError::keys)?;
    let keys: Vec<&str> = args.keys.iter().map(Chord::as_str).collect();
    println!(
        "keyboard: {udid} pressed {} (full keyboard access {state})",
        keys.join(" ")
    );
    changes::SIM_KEYBOARD.unread(device).print();
    Ok(())
}

/// Why keys are not sent: Full Keyboard Access is written on and a runner
/// is up on `runner`. Measured with the same keys on one boot, runner up
/// and down in turn: with both, the first key shows the outline and no
/// further key registers. Without Full Keyboard Access a runner changes
/// nothing about the keys.
fn keys_refused(udid: &str, full_access: bool, runner: Option<u16>) -> Option<String> {
    let port = runner.filter(|_| full_access)?;
    Some(format!(
        "{udid} has Full Keyboard Access on and a runner up on port {port}: with both, the \
         first key registers and the rest are ignored. Turn one off first:\n  \
         smix sim keyboard --device {udid} --full-access off\n  \
         smix runner down --device {udid}"
    ))
}

/// When the preference read is the one the system acts on: on is taken up
/// at a boot (measured, iPadOS 27), off at once.
fn takes_effect(read: bool, rebooted: bool) -> &'static str {
    if read && !rebooted {
        "next boot"
    } else {
        "now"
    }
}

/// The result of writing Full Keyboard Access, from the preference read
/// afterwards.
fn full_access_said(
    device: Option<Device>,
    asked: bool,
    rebooted: bool,
    read: Result<bool, smix_simctl::DeviceControlError>,
) -> Outcome {
    let (after, verified) = written(asked, read);
    let result = changes::SIM_KEYBOARD.read(device, verified);
    match after {
        // the preference is what is read; whether the system acts on it
        // yet is a matter of when it last booted
        Some(read) => result.after(&fields!({
            "fullKeyboardAccess": read,
            "takesEffect": takes_effect(read, rebooted),
        })),
        None => result,
    }
}

/// The setting read after it was written, held against what was asked.
fn written(
    asked: bool,
    read: Result<bool, smix_simctl::DeviceControlError>,
) -> (Option<bool>, Verified) {
    match read {
        Ok(read) if read == asked => (Some(read), Verified::read_as_asked(&read)),
        Ok(read) => (
            Some(read),
            Verified::differs(
                Cause::Device,
                ReadValue::of(read.into()),
                format!(
                    "full keyboard access was written {} and reads {}",
                    on_off(asked),
                    on_off(read)
                ),
            ),
        ),
        Err(e) => (
            None,
            Verified::unread(format!(
                "full keyboard access could not be read after it was written: {e}"
            )),
        ),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_wire::ReadOutcome;

    #[test]
    fn keys_are_refused_only_with_full_access_on_and_a_runner_up() {
        assert_eq!(keys_refused("U", false, None), None);
        assert_eq!(keys_refused("U", false, Some(22087)), None);
        assert_eq!(keys_refused("U", true, None), None);
        assert_eq!(
            keys_refused("U", true, Some(22087)).as_deref(),
            Some(
                "U has Full Keyboard Access on and a runner up on port 22087: with both, the \
                 first key registers and the rest are ignored. Turn one off first:\n  \
                 smix sim keyboard --device U --full-access off\n  \
                 smix runner down --device U"
            )
        );
    }

    #[test]
    fn on_without_a_reboot_is_said_to_wait_for_one() {
        assert_eq!(takes_effect(true, false), "next boot");
        assert_eq!(takes_effect(true, true), "now");
        assert_eq!(takes_effect(false, false), "now");
        assert_eq!(takes_effect(false, true), "now");
    }

    /// On or off, with or without a reboot, read as on, as off or not at
    /// all, and the keys that leave nothing to read: each ends in a result,
    /// and one that is not verified says why. The command has no enum to
    /// walk, so every value of its two switches is.
    #[test]
    fn every_write_of_full_access_and_every_key_press_ends_in_a_result() {
        let device = || {
            Some(Device {
                id: "U".into(),
                kind: smix_simctl::registry::DeviceKind::Simulator,
            })
        };
        let reads = || {
            let gone = smix_simctl::DeviceControlError::non_zero_exit("defaults", 1, String::new());
            [Ok(true), Ok(false), Err(gone)]
        };
        let held = |result: Outcome, yes: bool, at: &str| {
            let json = serde_json::to_value(&result).expect("a result serializes");
            let object = json.as_object().unwrap_or_else(|| panic!("{at}: {json}"));
            // a reading that differs fails the command
            assert_eq!(object["ok"], object["readOutcome"] != "differs", "{at}");
            assert_eq!(object["verb"], "sim keyboard", "{at}");
            assert_eq!(object["verified"], yes, "{at}");
            match object["why"].as_str() {
                Some(why) => assert!(!yes && !why.trim().is_empty(), "{at}: {json}"),
                None => assert!(yes, "{at}: {json}"),
            }
        };
        let (mut built, mut as_asked) = (0, 0);
        for asked in [true, false] {
            for rebooted in [true, false] {
                for read in reads() {
                    let at = format!("asked={asked} rebooted={rebooted} read={read:?}");
                    let yes = matches!(&read, Ok(read) if *read == asked);
                    held(full_access_said(device(), asked, rebooted, read), yes, &at);
                    built += 1;
                    as_asked += usize::from(yes);
                }
            }
        }
        assert_eq!(built, 2 * 2 * reads().len());
        assert_eq!(as_asked, 4);
        held(
            changes::SIM_KEYBOARD.unread(device()),
            false,
            "keys pressed",
        );
    }

    #[test]
    fn the_setting_read_after_the_write_decides() {
        assert_eq!(
            written(true, Ok(true)),
            (Some(true), Verified::read_in_a_test())
        );
        assert_eq!(
            written(true, Ok(false)),
            (
                Some(false),
                Verified::differs(
                    Cause::Device,
                    ReadValue::of(false.into()),
                    "full keyboard access was written on and reads off"
                )
            )
        );
        let unreadable =
            smix_simctl::DeviceControlError::non_zero_exit("defaults", 1, "gone".to_string());
        let (after, verified) = written(false, Err(unreadable));
        assert_eq!(after, None);
        assert_eq!(verified.read_outcome(), ReadOutcome::Unread);
        let why = verified
            .why()
            .expect("a read that failed was taken as verified");
        assert!(
            why.starts_with("full keyboard access could not be read after it was written: "),
            "{why}"
        );
    }

    #[test]
    fn full_access_read_otherwise_fails_the_write() {
        let (_, verified) = written(true, Ok(false));
        crate::outcome::held::result_fails_on_what_it_read(
            changes::SIM_KEYBOARD.read(None, verified),
            "sim keyboard",
        );
    }
}
