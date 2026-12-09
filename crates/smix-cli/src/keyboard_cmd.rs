//! `smix sim keyboard --device <device> [keys…]` — press keys on a simulator's
//! hardware keyboard, or switch Full Keyboard Access.

use crate::outcome::{Device, Verified, changes, fields};
use crate::runner_target::refuse_beside_a_runner;
use smix_simctl::SimctlClient;
use smix_simctl::keyboard::{Chord, press};

/// What the command line said.
#[derive(clap::Args, Debug)]
pub struct KeyboardArgs {
    /// Which simulator, by UDID or registry alias.
    #[arg(long)]
    pub device: String,
    /// Keys to press, one after another: `tab shift+tab down space return
    /// escape`, letters, and ctrl/shift/alt/cmd with `+`. Left out, print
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
        let (after, verified) = written(on, simctl.full_keyboard_access(&udid).await);
        let result = changes::SIM_KEYBOARD.done(device, verified);
        match after {
            Some(read) => result.after(&fields!({ "fullKeyboardAccess": read })),
            None => result,
        }
        .print();
        return Ok(());
    }
    let on = simctl.full_keyboard_access(&udid).await?;
    let state = if on { "on" } else { "off" };
    if args.keys.is_empty() {
        println!("keyboard: {udid} full keyboard access {state}");
        return Ok(());
    }
    // measured with the same keys on one boot, runner up and down in turn:
    // a UI-test session shows the outline and then takes no further key
    refuse_beside_a_runner(
        &udid,
        "while one is, Full Keyboard Access takes the first key and ignores the rest",
    )?;
    press(&udid, &args.keys)
        .await
        .map_err(crate::CliError::Other)?;
    let keys: Vec<&str> = args.keys.iter().map(Chord::as_str).collect();
    println!(
        "keyboard: {udid} pressed {} (full keyboard access {state})",
        keys.join(" ")
    );
    changes::SIM_KEYBOARD
        .done(device, Verified::No(KEYS_UNREAD.into()))
        .noted()
        .print();
    Ok(())
}

/// Why pressed keys are never verified: only `--full-access` leaves
/// something the host can read.
const KEYS_UNREAD: &str =
    "a key press leaves nothing the host can read; what it moved or typed is the app's state";

/// The setting read after it was written, held against what was asked.
fn written(
    asked: bool,
    read: Result<bool, smix_simctl::DeviceControlError>,
) -> (Option<bool>, Verified) {
    match read {
        Ok(read) if read == asked => (Some(read), Verified::Yes),
        Ok(read) => (
            Some(read),
            Verified::No(format!(
                "full keyboard access was written {} and reads {}",
                on_off(asked),
                on_off(read)
            )),
        ),
        Err(e) => (
            None,
            Verified::No(format!(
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

    #[test]
    fn the_setting_read_after_the_write_decides() {
        assert_eq!(written(true, Ok(true)), (Some(true), Verified::Yes));
        assert_eq!(
            written(true, Ok(false)),
            (
                Some(false),
                Verified::No("full keyboard access was written on and reads off".into())
            )
        );
        let unreadable =
            smix_simctl::DeviceControlError::non_zero_exit("defaults", 1, "gone".to_string());
        let (after, verified) = written(false, Err(unreadable));
        assert_eq!(after, None);
        let Verified::No(why) = verified else {
            panic!("a read that failed was taken as verified");
        };
        assert!(
            why.starts_with("full keyboard access could not be read after it was written: "),
            "{why}"
        );
    }
}
