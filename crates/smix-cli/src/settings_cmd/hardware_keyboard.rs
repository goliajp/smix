//! `hardware-keyboard`: whether an iPhone or iPad simulator has a hardware
//! keyboard connected. Set through CoreSimulator on the Mac, read through
//! a runner on the device: nothing outside the device reports it.

use smix_runner_client::{HardwareKeyboard, HttpRunnerClient};

use super::key::Key;

/// Why Android has no such setting.
pub(super) const NOT_ON_ANDROID: &str = "this is an iPhone or iPad simulator's hardware keyboard; an emulator takes \
     `smix press-key` keys and combinations without connecting one";

/// Why the setting is not one of this machine's defaults.
pub(super) fn not_a_default(key: Key) -> Option<&'static str> {
    (key == Key::HardwareKeyboard).then_some(
        "a connected keyboard is a device's state, read through a runner, and a boot has no \
         runner up to read it; set it on the device after `smix runner up`",
    )
}

/// What a change says of a setting that could not be read afterwards.
pub(super) fn unread(key: Key) -> &'static str {
    if key == Key::HardwareKeyboard {
        "was not read back: it is read through a runner on the device, and none answered \
         (bring one up with `smix runner up` and read it with `smix sim settings`)"
    } else {
        "reads nothing"
    }
}

/// Why the simulator whose runtime is `runtime` takes no hardware keyboard
/// from smix: only an iPhone's or iPad's is measured.
pub(super) fn refused_on(udid: &str, runtime: Option<&str>) -> Option<String> {
    let kind = match runtime {
        Some(r) if r.contains("SimRuntime.iOS") => return None,
        Some(r) if r.contains("SimRuntime.watchOS") => "an Apple Watch simulator",
        Some(r) if r.contains("SimRuntime.tvOS") => "an Apple TV simulator",
        Some(r) if r.contains("SimRuntime.xrOS") => "an Apple Vision Pro simulator",
        Some(_) => "not an iPhone or iPad simulator",
        None => "not a simulator simctl lists with a runtime",
    };
    Some(format!(
        "hardware-keyboard: {udid} is {kind}; connecting a hardware keyboard is measured on \
         iPhone and iPad simulators only, and smix sets it nowhere else"
    ))
}

/// Connect or disconnect the keyboard of the booted simulator `udid`.
pub(super) fn set(udid: &str, on: bool) -> Result<(), String> {
    let runtime = smix_simctl::devices::runtime_for_device(udid).map_err(|e| e.to_string())?;
    if let Some(why) = refused_on(udid, runtime.as_deref()) {
        return Err(why);
    }
    smix_simctl::keyboard::set_hardware_keyboard(udid, on)
}

/// Whether a keyboard is connected, as the runner recorded for `udid`
/// reads it on the device. `None` when no runner is recorded, the one
/// recorded does not answer, or it has no keyboard state to report:
/// unknown, which is not off.
pub(super) async fn read(udid: &str) -> Option<bool> {
    let port = crate::runner_target::recorded_runner_port(udid).ok()??;
    let state = HttpRunnerClient::new(port).keyboard_state().await.ok()??;
    Some(state.hardware_keyboard == HardwareKeyboard::Connected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_iphone_or_ipad_simulator_takes_a_keyboard() {
        let rt = |os: &str| format!("com.apple.CoreSimulator.SimRuntime.{os}-27-2");
        assert_eq!(refused_on("U", Some(&rt("iOS"))), None);
        let mut refused = 0;
        for (os, kind) in [
            ("watchOS", "an Apple Watch simulator"),
            ("tvOS", "an Apple TV simulator"),
            ("xrOS", "an Apple Vision Pro simulator"),
            ("carOS", "not an iPhone or iPad simulator"),
        ] {
            assert_eq!(
                refused_on("U", Some(&rt(os))),
                Some(format!(
                    "hardware-keyboard: U is {kind}; connecting a hardware keyboard is measured \
                     on iPhone and iPad simulators only, and smix sets it nowhere else"
                )),
                "{os}"
            );
            refused += 1;
        }
        assert_eq!(refused, 4);
        let unlisted = refused_on("U", None).expect("a device with no runtime is refused");
        assert!(
            unlisted.contains("not a simulator simctl lists"),
            "{unlisted}"
        );
    }

    #[test]
    fn it_is_the_one_setting_that_is_not_a_default_and_says_why_it_was_not_read() {
        let mut kept_out = 0;
        for key in Key::ALL {
            if not_a_default(key).is_some() {
                assert_eq!(key, Key::HardwareKeyboard);
                assert!(unread(key).starts_with("was not read back: it is read through a runner"));
                kept_out += 1;
            } else {
                assert_eq!(unread(key), "reads nothing");
            }
        }
        assert_eq!(kept_out, 1);
    }

    #[test]
    fn it_is_on_or_off_on_ios_and_refused_by_name_on_android() {
        use crate::settings_cmd::key::{Platform, Value};
        let key = Key::named("hardware-keyboard").expect("a setting of that name");
        assert_eq!(key, Key::HardwareKeyboard);
        assert_eq!(key.parse("on", Platform::Ios), Ok(Value::Bool(true)));
        assert_eq!(key.parse("off", Platform::Ios), Ok(Value::Bool(false)));
        assert!(key.parse("connected", Platform::Ios).is_err());
        assert_eq!(key.missing_on(Platform::Ios), None);
        assert_eq!(key.missing_on(Platform::Android), Some(NOT_ON_ANDROID));
    }

    #[test]
    fn a_change_that_no_runner_read_says_so_and_one_read_otherwise_says_what_it_read() {
        use crate::settings_cmd::key::Value;
        use crate::settings_cmd::missed_words;
        let on = Value::Bool(true);
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, None),
            "hardware-keyboard was set to on and was not read back: it is read through a \
             runner on the device, and none answered (bring one up with `smix runner up` and \
             read it with `smix sim settings`)"
        );
        assert_eq!(
            missed_words(Key::HardwareKeyboard, &on, Some(&Value::Bool(false))),
            "hardware-keyboard was set to on and reads off"
        );
        assert_eq!(
            missed_words(Key::BoldText, &on, None),
            "bold-text was set to on and reads nothing"
        );
    }
}
