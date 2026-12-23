use super::*;

use crate::settings_cmd::result::read_as_asked;
use smix_runner_wire::ReadOutcome;

fn settings() -> BTreeMap<Key, Value> {
    BTreeMap::from([
        (Key::ScreenReader, Value::Bool(true)),
        (Key::BoldText, Value::Bool(true)),
    ])
}

/// The misses of an app that read `last`, and `previous` before it.
fn missed(last: &serde_json::Value, previous: Option<&serde_json::Value>) -> Vec<Miss> {
    missed_by_the_app((Platform::Ios, &settings()), last, previous)
}

fn value(switch: &str, app: bool) -> ReadValue {
    ReadValue::of(json!({ "switch": switch, "setting": true, "app": app }))
}

/// A switch an app reads otherwise at both looks fails although another
/// one changed between them.
#[test]
fn each_switch_is_held_by_its_own_last_two_looks() {
    let last = json!({ "screenReader": false, "boldText": false });
    let previous = json!({ "screenReader": false, "boldText": true });
    let rows = missed(&last, Some(&previous));
    let [screen_reader, bold_text] = rows.as_slice() else {
        panic!("two misses: {rows:?}")
    };
    assert_eq!(
        screen_reader.not().read(),
        Some(&value("screen-reader", false))
    );
    assert_eq!(screen_reader.not().last_reads(), None);
    assert_eq!(
        bold_text.not().last_reads(),
        Some(&[value("bold-text", true), value("bold-text", false)])
    );
    assert!(
        bold_text
            .why()
            .contains("an app reads it on at one look and off at the next"),
        "{bold_text:?}"
    );
    let verified = read_as_asked(&last, &rows);
    assert_eq!(verified.read_outcome(), ReadOutcome::Differs);
    assert_eq!(verified.last_reads(), None);
}

/// A look whose answer had no such switch did not read another value.
#[test]
fn a_switch_the_look_before_did_not_name_is_not_called_changed() {
    let last = json!({ "screenReader": false });
    for previous in [None, Some(json!({})), Some(json!({ "screenReader": null }))] {
        let rows = missed(&last, previous.as_ref());
        assert_eq!(rows.len(), 1);
        let not = rows[0].not();
        assert_eq!((not.whose(), not.last_reads()), (None, None), "{not:?}");
    }
}

/// The change as `sim accessibility` prints it.
#[test]
fn sim_accessibility_reads_the_same_other_value_at_its_last_two_looks() {
    let app = json!({ "screenReader": false });
    let rows = missed(&app, Some(&app));
    assert_eq!(rows[0].not().read(), Some(&value("screen-reader", false)));
    let device = crate::outcome::held::devices().remove(0);
    let result = super::super::said(device, &settings(), &settings(), Some(app), &rows);
    let said = serde_json::to_value(&result).expect("a result serializes");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    assert!(said.get("lastReads").is_none(), "{said}");
}

#[test]
fn a_listing_whose_app_reads_otherwise_fails_with_what_it_read() {
    let row = AppDisagreement {
        key: Key::ScreenReader,
        setting: true,
        app: false,
    }
    .read_once();
    let error = super::super::read_only_said("U", &[row]).expect_err("the listing fails");
    let crate::CliError::Failed { failure, .. } = error else {
        panic!("a named failure: {error:?}");
    };
    let printed = crate::outcome::failure::Printed {
        verb: Some("sim accessibility"),
        device: None,
        failure: &failure,
    };
    let json = serde_json::to_value(printed).expect("a failure serializes");
    crate::outcome::held::fails_on_what_it_read(&json, "sim accessibility");
}
