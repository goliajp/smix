//! `cleanup --orphans` names every settings row it left on a device it
//! does not ask: a line each on stdout, and a list in the `--json` result
//! that is there, empty, when it left none.
//!
//! Each test has a machine directory of its own; no device is behind any
//! of it, and every identifier is of a made-up shape.

use super::cleanup_orphans_says_what_it_read::{
    LISTINGS, NO_KIND, PHONE, Place, SIMULATOR, object, place,
};
use serde_json::{Value, json};

/// A machine with a settings row for a registered phone and one for a
/// device of no known kind, whose simulators cannot be listed.
fn a_phone_and_a_device_of_no_kind(tag: &str) -> Place {
    let place = place(tag, "Shutdown", 0);
    let registered = place.smix(&[
        "sim",
        "register",
        "made-up-phone",
        "--device",
        PHONE,
        "--kind",
        "physical-android",
    ]);
    assert_eq!(registered.status.code(), Some(0), "{registered:?}");
    place.a_setting_left_changed(PHONE);
    place.a_setting_left_changed(NO_KIND);
    place
}

/// The lines of `stdout` that say a row was left.
fn left_lines(stdout: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter(|line| line.starts_with("left "))
        .map(str::to_string)
        .collect()
}

/// The result's list of rows left; a result without one fails here.
fn settings_left(result: &Value) -> &Vec<Value> {
    result
        .get("settingsLeft")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the result has no list of the rows it left: {result}"))
}

fn row_of<'a>(rows: &'a [Value], id: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["device"] == id)
        .unwrap_or_else(|| panic!("no row left is named for {id}: {rows:?}"))
}

#[test]
fn each_row_left_is_a_line_on_stdout() {
    let place = a_phone_and_a_device_of_no_kind("orphans-left-text");
    let out = place.smix(&["cleanup", "--orphans"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let lines = left_lines(&out.stdout);
    assert_eq!(
        lines.len(),
        2,
        "stdout does not have one line for each row left: {out:?}"
    );
    for (id, why) in [
        (PHONE, "registered as a physical device"),
        (NO_KIND, "what kind of device"),
    ] {
        let starts = format!("left {id}'s settings as they are: ");
        let named: Vec<&String> = lines.iter().filter(|l| l.starts_with(&starts)).collect();
        assert_eq!(named.len(), 1, "{id} is not named once: {lines:?}");
        assert!(
            named[0].contains(why),
            "why {id}'s row was left is not said: {}",
            named[0]
        );
        assert_eq!(place.changed(id), 1, "{id}'s ledger lost its row");
    }
}

#[test]
fn each_row_left_is_an_entry_of_the_result() {
    let place = a_phone_and_a_device_of_no_kind("orphans-left-json");
    for args in [
        &["cleanup", "--orphans", "--json"][..],
        &["cleanup", "--orphans", "--dry-run", "--json"][..],
    ] {
        let out = place.smix(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        let result = object(&out);
        assert_eq!(result["ok"], true, "{result}");
        let rows = settings_left(&result);
        assert_eq!(rows.len(), 2, "{args:?}: {result}");

        let phone = row_of(rows, PHONE);
        assert_eq!(phone["kind"], "physical-android", "{phone}");
        let why = phone["why"].as_str().expect("a reason");
        assert!(why.contains("registered as a physical device"), "{why}");

        let no_kind = row_of(rows, NO_KIND);
        assert!(
            no_kind.get("kind").is_some_and(Value::is_null),
            "a device of no known kind is not given `kind: null`: {no_kind}"
        );
        let why = no_kind["why"].as_str().expect("a reason");
        assert!(why.contains("what kind of device"), "{why}");
    }
    assert_eq!(place.changed(PHONE), 1);
    assert_eq!(place.changed(NO_KIND), 1);
}

/// A simulator that is off keeps its row too, and is asked of its list:
/// it is not one of the rows left unasked, so the list is there and empty.
#[test]
fn a_cleanup_that_left_no_row_unasked_says_an_empty_list() {
    let place = place("orphans-left-none", "Shutdown", 2 * LISTINGS);
    place.a_setting_left_changed(SIMULATOR);

    let out = place.smix(&["cleanup", "--orphans", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let result = object(&out);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result.get("settingsLeft"), Some(&json!([])), "{result}");

    let out = place.smix(&["cleanup", "--orphans"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(left_lines(&out.stdout).len(), 0, "{out:?}");
}
