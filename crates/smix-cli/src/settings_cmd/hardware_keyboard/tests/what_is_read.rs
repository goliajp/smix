use super::*;

/// Off reads as off from the record alone, so a change to off is read
/// back only when the device was read and agrees.
#[test]
fn off_is_read_back_only_when_the_device_was_read_and_agrees() {
    use crate::settings_cmd::key::Value;
    use crate::settings_cmd::read_back::{Look, miss_of};
    const BOUND: crate::outcome::looked::Ended = crate::outcome::looked::Ended::Bound;
    let off = Value::Bool(false);
    let after = |device| {
        let (on, keyboard) = said("U", Ok(false), device);
        let on = on.map(Value::Bool);
        let look = Look {
            read: on.as_ref(),
            keyboard: &keyboard,
        };
        miss_of(Key::HardwareKeyboard, &off, &look, Some(&look), BOUND)
            .map(|miss| miss.why().to_owned())
    };
    assert_eq!(after(Ok(false)), None);
    assert_eq!(
        after(Ok(true)),
        Some(
            "hardware-keyboard was set to off, and the device reports a connected hardware \
             keyboard that smix did not set; keys are sent as with none connected until \
             `smix sim settings --device U hardware-keyboard=on` sets it"
                .to_string()
        )
    );
    assert_eq!(
        after(Err("no runner is recorded".into())),
        Some(
            "hardware-keyboard was set to off, and it was not set on through smix, and what \
             the device reports was not read: no runner is recorded"
                .to_string()
        )
    );
    // a note on the keyboard is no word on another setting
    let (_, noted) = said("U", Ok(false), Ok(true));
    let look = Look {
        read: Some(&off),
        keyboard: &noted,
    };
    assert!(miss_of(Key::BoldText, &off, &look, Some(&look), BOUND).is_none());
}

#[test]
fn the_setting_reads_on_only_where_it_was_set_through_smix_and_the_device_agrees() {
    let none = KeyboardRead::default;
    let mut cells = 0;
    let mut cell = |set: Result<bool, String>, device: Result<bool, String>, want| {
        assert_eq!(
            said("U", set.clone(), device.clone()),
            want,
            "{set:?} {device:?}"
        );
        cells += 1;
    };
    let unknown = |why: &str| {
        let unread = Some(why.to_string());
        (
            None,
            KeyboardRead {
                unread,
                ..Default::default()
            },
        )
    };
    let off_noting = |note: &str| {
        let note = Some(note.to_string());
        (
            Some(false),
            KeyboardRead {
                note,
                ..Default::default()
            },
        )
    };
    let unread = || Err("no runner is recorded".to_string());
    cell(Ok(true), Ok(true), (Some(true), none()));
    cell(
        Ok(true),
        Ok(false),
        unknown(
            "hardware-keyboard was set on for U through smix and the device now reports \
             none connected; set it again with `smix sim settings --device U \
             hardware-keyboard=on`",
        ),
    );
    cell(Ok(true), unread(), unknown("no runner is recorded"));
    cell(Ok(false), Ok(false), (Some(false), none()));
    cell(
        Ok(false),
        Ok(true),
        off_noting(
            "the device reports a connected hardware keyboard that smix did not set; keys \
             are sent as with none connected until `smix sim settings --device U \
             hardware-keyboard=on` sets it",
        ),
    );
    cell(
        Ok(false),
        unread(),
        off_noting(
            "it was not set on through smix, and what the device reports was not read: no \
             runner is recorded",
        ),
    );
    for device in [Ok(true), Ok(false), unread()] {
        cell(
            Err("the record is not json".into()),
            device,
            unknown(
                "whether hardware-keyboard was set on for U through smix could not be \
                 read: the record is not json",
            ),
        );
    }
    assert_eq!(cells, 9);
}

#[test]
fn a_keyboard_set_on_is_written_down_under_the_machine_directory_and_off_removes_it() {
    let machine = tempfile::tempdir().expect("a directory");
    let files = || {
        let mut found = Vec::new();
        let mut dirs = vec![machine.path().to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("a directory") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    found.push(path);
                }
            }
        }
        found
    };
    assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(false));
    written_down(machine.path(), "U-1", true).expect("written down");
    assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(true));
    assert_eq!(
        files(),
        [machine.path().join("hardware-keyboard").join("U-1")],
        "one record, under the machine directory"
    );
    written_down(machine.path(), "U-1", false).expect("forgotten");
    assert_eq!(record::set_through_smix(machine.path(), "U-1"), Ok(false));
    assert_eq!(files(), Vec::<PathBuf>::new());
    written_down(machine.path(), "U-1", false).expect("off twice is off");

    let refused = written_down(machine.path(), "a/b", true).expect_err("not a device's id");
    assert_eq!(refused.whose(), smix_error::Cause::Flow);
    let said = refused.to_string();
    assert!(
        said.starts_with(
            "hardware-keyboard was set to on on a/b, and that could not be written down: "
        ),
        "{said}"
    );
}
