use super::*;
use crate::outcome::read_once::ReadOnceAt;
use crate::outcome::result::Outcome;
use crate::outcome::{Device, fields};
use smix_driver::key_route::KeyAsked;
use smix_driver::{KeyPressed, KeyRead, press_key_read};
use smix_runner_client::FocusedElement;

/// The key the command line names: a key as a flow's `pressKey` names it
/// ([`smix_input::KeyName::from_name`]), or with a `+` a combination (`shift+tab`).
fn asked(key_str: &str) -> Result<KeyAsked, ActError> {
    key_str
        .parse::<KeyAsked>()
        .map_err(|e| ActError::BadSelector(format!("key:{key_str}"), e))
}

/// `smix press-key <key>` — press a key, or a key with modifiers held.
pub async fn cmd_press_key(key_str: String, port: u16, platform: Platform) -> Result<(), ActError> {
    let key = asked(&key_str)?;
    let driver = driver_for(platform, port);
    let read = press_key_read(driver.as_ref(), &key, key_str.trim())
        .await
        .map_err(ActError::line)?;
    println!("pressed key:{key_str}");
    match read {
        KeyRead::Back(back) => {
            let verified = match back.seen() {
                Ok(()) => Verified::read_as_asked(&back),
                Err(why) => why.into(),
            };
            changes::PRESS_KEY.read(acted_on(), verified).print();
        }
        KeyRead::Nothing => changes::PRESS_KEY.unread(acted_on()).print(),
        KeyRead::Key(pressed) => {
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
        .read_at_on(ReadOnceAt::PressKeyFocus, Platform::Ios)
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
