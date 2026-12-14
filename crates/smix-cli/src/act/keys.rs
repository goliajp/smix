use super::*;
use crate::outcome::result::Outcome;
use crate::outcome::{Device, fields};
use smix_driver::KeyPressed;
use smix_driver::key_route::KeyAsked;
use smix_runner_client::FocusedElement;

/// The key the command line names: a key as a flow's `pressKey` names it
/// ([`KeyName::from_name`]), or with a `+` a combination (`shift+tab`).
fn asked(key_str: &str) -> Result<KeyAsked, ActError> {
    key_str
        .parse::<KeyAsked>()
        .map_err(|e| ActError::BadSelector(format!("key:{key_str}"), e))
}

/// `smix press-key <key>` — press a key, or a key with modifiers held.
pub async fn cmd_press_key(key_str: String, port: u16, platform: Platform) -> Result<(), ActError> {
    let key = asked(&key_str)?;
    let failed = ActError::line;
    if key == KeyAsked::Key(KeyName::Back) {
        // the trait's back drops which of its readings the runner settled by
        let settled_by = match platform {
            Platform::Ios => {
                let d = SimctlDriver::new(runner_client(port));
                d.back_saying().await
            }
            Platform::Android => {
                let d = AndroidDriver::new(runner_client(port));
                d.back_saying().await
            }
        };
        let verified = back_seen(settled_by.map_err(failed)?.as_deref());
        println!("pressed key:{key_str}");
        changes::PRESS_KEY.read(acted_on(), verified).print();
        return Ok(());
    }
    match platform {
        Platform::Android => {
            let driver = driver_for(platform, port);
            match key {
                KeyAsked::Key(name) => driver.press_key(name).await,
                KeyAsked::Combo(combo) => driver.press_key_combo(&combo).await,
            }
            .map_err(failed)?;
            println!("pressed key:{key_str}");
            changes::PRESS_KEY.unread(acted_on()).print();
        }
        Platform::Ios => {
            let pressed = SimctlDriver::new(runner_client(port))
                .press_key_saying(&key, key_str.trim())
                .await
                .map_err(failed)?;
            println!("pressed key:{key_str}");
            println!("  sent as: {}", pressed.sent_as.as_str());
            if let (Some(before), Some(after)) = (&pressed.before, pressed.after_state()) {
                println!(
                    "  focused: {} -> {}",
                    named(before.focused.as_ref()),
                    named(after.focused.as_ref())
                );
            }
            pressed_on_ios(acted_on(), &pressed).print();
        }
    }
    Ok(())
}

fn named(focused: Option<&FocusedElement>) -> String {
    focused.map_or_else(|| "nothing".into(), FocusedElement::to_string)
}

/// What a key press on an iPhone or iPad says: how the key was sent, and
/// where the keyboard state was read, what had focus before and after.
fn pressed_on_ios(device: Option<Device>, pressed: &KeyPressed) -> Outcome {
    let sent_as = pressed.sent_as.as_str();
    let (Some(before), Some(moved)) = (&pressed.before, pressed.focus_moved()) else {
        let after = fields!({ "sentAs": sent_as });
        return match pressed.focus_moved() {
            // a device button: no state is read around it
            Some(Err(why)) => changes::PRESS_KEY
                .read(device, Verified::unread(why))
                .after(&after),
            // a device whose runner reports no keyboard state
            Some(Ok(())) | None => changes::PRESS_KEY.unread(device).after(&after),
        };
    };
    let verified = match moved {
        Ok(()) => Verified::read_as_asked(&pressed.after),
        Err(stayed) => Verified::unread(stayed),
    };
    let read = changes::PRESS_KEY
        .read(device, verified)
        .looked(pressed.looked)
        .before(&fields!({ "focused": before.focused }));
    match pressed.after_state() {
        Some(after) => read.after(&fields!({
            "focused": after.focused,
            "hardwareKeyboard": after.hardware_keyboard,
            "hardwareKeyboardSet": pressed.hardware_keyboard_set,
            "sentAs": sent_as,
        })),
        // the key was sent and nothing was read after it
        None => read.after(&fields!({ "sentAs": sent_as })),
    }
}

#[cfg(test)]
mod tests;
