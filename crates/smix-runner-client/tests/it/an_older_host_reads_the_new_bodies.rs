//! A host from before the read of a typed field still reads the new
//! bodies right: a field that reads other text, or that a clear left full,
//! is a failure that names its kind, and a matched field is an ok.

use serde::Deserialize;

// what a host that predates readOutcome reads; frozen
#[derive(Deserialize)]
// `saw` and `method` are parsed as that host parsed them and never read here
#[allow(dead_code)]
struct OlderHostReads {
    ok: Option<bool>,
    error: Option<String>,
    saw: Option<String>,
    method: Option<String>,
}

fn read(body: serde_json::Value) -> OlderHostReads {
    serde_json::from_value(body).expect("an older host parses it")
}

#[test]
fn a_reading_that_fails_is_a_failure_to_an_older_host_and_a_match_is_an_ok() {
    // iOS /fill and Android /input-text when the field reads other text;
    // iOS /fill and Android /clear-text when a clear left the field full
    let failing = [
        serde_json::json!({"ok": false, "error": "text_did_not_land", "readOutcome": "differs",
            "masked": false, "typedLength": 7, "heldLength": 8, "heldText": "555-1234", "saw": "lengths"}),
        serde_json::json!({"ok": false, "status": "text_did_not_land", "error": "text_did_not_land",
            "method": "type", "readOutcome": "differs", "masked": false, "typedLength": 3,
            "heldLength": 2, "heldText": "ab", "saw": "the field went from 0 to 2 characters"}),
        serde_json::json!({"ok": false, "error": "field_not_empty", "masked": false, "beforeLength": 3,
            "remainsLength": 1, "remainsText": "x", "clears": 2}),
        serde_json::json!({"ok": false, "status": "field_not_empty", "error": "field_not_empty",
            "method": "set-text", "deletes": 3, "held": 1, "masked": false, "beforeLength": 3,
            "clears": 2, "remainsLength": 1, "saw": "1 character after 2 clears"}),
    ];
    for body in failing {
        let older = read(body.clone());
        assert_eq!(older.ok, Some(false), "{body}");
        assert!(older.error.is_some(), "{body}");
    }
    let matched = [
        serde_json::json!({"ok": true, "readOutcome": "matched", "masked": false, "typedLength": 3,
            "heldLength": 3}),
        serde_json::json!({"ok": true, "status": "ok", "method": "type", "readOutcome": "matched",
            "masked": false, "typedLength": 3, "heldLength": 3}),
    ];
    for body in matched {
        assert_eq!(read(body.clone()).ok, Some(true), "{body}");
    }
}
