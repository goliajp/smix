//! A key is a hardware key only on a simulator whose keyboard the caller
//! set on through smix and that reports one connected. A keyboard the
//! device reports and nobody set through smix is not pressed, and one that
//! was set and is no longer reported stops the key.

use smix_driver::Driver;
use smix_driver::key_route::SentAs;
use smix_input::KeyName;

use super::a_key_goes_where_the_keyboard_state_says::{
    Pressed, Recorded, UDID, device_recorded, key, no_keys, state,
};

#[tokio::test]
async fn a_key_says_whether_the_keyboard_was_set_through_smix() {
    let mut said = Vec::new();
    for (keyboard, set) in [
        ("connected", true),
        ("connected", false),
        ("not-connected", false),
    ] {
        let (driver, _asked, _host) = device_recorded(
            &[
                state(keyboard, "simulator", None),
                state(keyboard, "simulator", None),
            ],
            Pressed::default(),
            Recorded(Ok(set)),
        );
        let pressed = driver
            .press_key_saying(&key(KeyName::Return), "return")
            .await
            .expect("pressed");
        said.push((pressed.sent_as, pressed.hardware_keyboard_set));
    }
    assert_eq!(
        said,
        [
            (SentAs::HardwareKey, true),
            (SentAs::SoftwareKeyboard, false),
            (SentAs::SoftwareKeyboard, false),
        ]
    );
}

#[tokio::test]
async fn a_keyboard_the_device_reports_and_nobody_set_is_not_pressed() {
    let reports_one = || [state("connected", "simulator", None)];
    let (driver, asked, host) =
        device_recorded(&reports_one(), Pressed::default(), Recorded(Ok(false)));
    Driver::press_key(&driver, KeyName::Return)
        .await
        .expect("the software keyboard's return");
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);

    let (driver, asked, host) =
        device_recorded(&reports_one(), Pressed::default(), Recorded(Ok(false)));
    let failure = Driver::press_key(&driver, KeyName::Tab)
        .await
        .expect_err("the keyboard was not set through smix");
    assert_eq!(
        failure.message,
        format!(
            "pressing tab: this simulator reports a connected hardware keyboard that was not \
             set through smix, and smix presses hardware keys only on a keyboard set through \
             it; the software keyboard has no tab key. Set it with `smix sim settings --device \
             {UDID} hardware-keyboard=on` and press tab again."
        )
    );
    // connecting a keyboard, or not asking for tab, is the flow's to do
    assert_eq!(failure.cause, smix_error::Cause::Flow);
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn a_keyboard_set_through_smix_and_no_longer_reported_stops_every_keyboard_key() {
    let mut stopped = 0;
    for name in [
        KeyName::Tab,
        KeyName::Return,
        KeyName::Space,
        KeyName::Delete,
    ] {
        let (driver, asked, host) = device_recorded(
            &[state("not-connected", "simulator", None)],
            Pressed::default(),
            Recorded(Ok(true)),
        );
        let failure = Driver::press_key(&driver, name)
            .await
            .expect_err("what was set is no longer so");
        assert_eq!(
            failure.message,
            format!(
                "pressing {name}: a hardware keyboard was set on for this simulator through \
                 smix, and the device now reports none connected, so the key is not pressed on \
                 either keyboard. Set it again with `smix sim settings --device {UDID} \
                 hardware-keyboard=on` and press {name} again."
            )
        );
        assert_eq!(failure.cause, smix_error::Cause::Device, "{name}");
        assert_eq!(host.keys(), no_keys(), "{name}");
        assert_eq!(asked.methods(), ["GET /keyboard-state"], "{name}");
        stopped += 1;
    }
    assert_eq!(stopped, 4);

    let (driver, asked, _host) = device_recorded(
        &[state("not-connected", "simulator", None)],
        Pressed::default(),
        Recorded(Ok(true)),
    );
    Driver::press_key(&driver, KeyName::Home)
        .await
        .expect("a device button does not depend on the keyboard");
    assert_eq!(asked.methods(), ["POST /press-key"]);
}

#[tokio::test]
async fn a_record_that_cannot_be_read_stops_the_key_and_says_why() {
    let (driver, asked, host) = device_recorded(
        &[state("connected", "simulator", None)],
        Pressed::default(),
        Recorded(Err("the record is not json")),
    );
    let failure = Driver::press_key(&driver, KeyName::Return)
        .await
        .expect_err("unknown is not unset");
    assert_eq!(
        failure.message,
        format!(
            "pressing return: whether a hardware keyboard was set on for {UDID} through smix \
             could not be read, so the key is not pressed: the record is not json"
        )
    );
    assert_eq!(failure.cause, smix_error::Cause::Host);
    assert_eq!(host.keys(), no_keys());
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}

#[tokio::test]
async fn a_physical_device_s_record_is_not_looked_up() {
    let (driver, asked, _host) = device_recorded(
        &[
            state("connected", "physical", None),
            state("connected", "physical", None),
        ],
        Pressed::default(),
        Recorded(Err("nobody asks")),
    );
    let pressed = driver
        .press_key_saying(&key(KeyName::Return), "return")
        .await
        .expect("the software keyboard's return");
    assert_eq!(
        (pressed.sent_as, pressed.hardware_keyboard_set),
        (SentAs::SoftwareKeyboard, false)
    );
    // the focus read stays where it was, so it is read again for the bound
    assert_eq!(
        asked.methods()[..3],
        [
            "GET /keyboard-state",
            "POST /press-key",
            "GET /keyboard-state"
        ]
    );
}
