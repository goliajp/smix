//! A declared secret is in no field of a failure, wherever a field's own
//! name mirrors what it holds, and the rest of the failure stays readable.

use serde_json::{Value, json};
use smix_error::{Cause, FailureCode};
use smix_runner_wire::typed::{FocusJudged, TypedRead};
use smix_selector::Selector;
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit, typed_without_secret};

const SECRET: &str = "hunter2-marker";

/// The secret, another case of it, and a piece of it.
const SAID: [&str; 3] = [SECRET, "HUNTER2-Marker", "nter2-mark"];

fn read(said: &str) -> TypedRead {
    TypedRead::unread(format!("the focus was in textField \"{said}\""))
}

/// A failure that says `said` in every field that can hold a field's words.
fn saying(said: &str) -> ExpectationFailure {
    let built = ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::ElementNotFound),
        message: format!("the focus was in textField \"{said}\""),
        hint: Some(format!("look at \"{said}\"")),
        suggestions: vec![format!("did you mean \"{said}\"")],
        device_log: vec![format!("focus on \"{said}\"")],
        ..FailureInit::caused_by(Cause::App)
    });
    let mut body = serde_json::to_value(built).expect("json");
    body["visibleElements"] = json!([{"role": "textField", "name": said, "text": said, "enabled": true,
        "id": said, "bounds": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}}]);
    body["focus"] = json!({"tappedSeen": true, "waitedMs": 6000,
        "focused": {"identifier": said, "type": "textField", "frame": [0.0, 0.0, 1.0, 1.0]}});
    let mut e: ExpectationFailure = serde_json::from_value(body).expect("a failure");
    e.selector = Some(selector_of(said));
    e.typed = Some(read(said));
    e
}

fn selector_of(said: &str) -> Selector {
    serde_json::from_value(json!({"id": said})).expect("a selector")
}

fn all_of(e: &ExpectationFailure) -> String {
    let said = serde_json::to_string(e).expect("json");
    format!("{said}\n{e:?}\n{e}").to_lowercase()
}

#[test]
fn a_declared_secret_is_masked_in_every_field_and_the_kind_is_still_said() {
    let mut walked = 0;
    for said in SAID {
        assert!(all_of(&saying(said)).contains(&said.to_lowercase()));
        let e = saying(said).without_secret(SECRET);
        let shown = all_of(&e);
        assert!(!shown.contains(&said.to_lowercase()), "{said}: {shown}");
        let focused = e.focus.as_ref().and_then(|f| f.focused.as_ref());
        let focused = focused.expect("what held the focus");
        assert_eq!(focused.identifier.as_deref(), Some("***"));
        assert_eq!(focused.r#type.as_deref(), Some("textField"));
        assert!(focused.frame.is_some());
        assert_eq!(e.message, "the focus was in textField \"***\"");
        assert_eq!(e.visible_elements[0].id.as_deref(), Some("***"));
        let why = e.typed.as_ref().and_then(TypedRead::why);
        assert_eq!(why, Some("the focus was in textField \"***\""));
        walked += 1;
    }
    assert_eq!(walked, 3);

    // names that are not the secret stay as they are
    let other = saying("email");
    let shown = all_of(&other);
    assert_eq!(all_of(&other.without_secret(SECRET)), shown);
}

#[test]
fn a_text_that_is_no_secret_leaves_identifiers_and_the_selector_readable() {
    let typed = "my-email@x.jp";
    let mut walked = 0;
    // the whole of it, and a piece
    for said in [typed, "email"] {
        let mut e = saying(said);
        e.typed = None;
        e.message = format!("aimed at id=\"{said}\", which holds \"my-email\"");
        let e = e.without_typed(typed);
        let held = e.focus.as_ref().and_then(|f| f.focused.clone());
        assert_eq!(held.and_then(|f| f.identifier).as_deref(), Some(said));
        let listed = &e.visible_elements[0];
        assert_eq!(listed.id.as_deref(), Some(said));
        assert_eq!(e.selector, Some(selector_of(said)));
        // what the element shows is masked
        assert_eq!(listed.text.as_deref(), Some("***"));
        assert_eq!(listed.name.as_deref(), Some("***"));
        assert!(e.message.ends_with("which holds \"***\""), "{}", e.message);
        walked += 1;
    }
    assert_eq!(walked, 2);
    let mut e = saying("email");
    e.typed = None;
    e.message = "aimed at id=\"email\"".into();
    assert_eq!(e.without_typed(typed).message, "aimed at id=\"email\"");
}

/// `at` in every place of a selector that holds a caller's words.
fn selectors(at: &str) -> Vec<Value> {
    let inner = json!({"id": at});
    let mut all = vec![
        json!({"id": at}),
        json!({"label": at}),
        json!({"text": at}),
        json!({"text": {"regex": at}}),
        json!({"ocrText": at}),
        json!({"role": "button", "name": at}),
        json!({"localizedText": {"en": at, "ja": at}}),
        json!({"anchor": inner, "dx": 1.0, "dy": 2.0}),
        json!({"fallback": [{"id": "other"}, inner]}),
        json!({"id": "other", "and": [inner]}),
    ];
    for relation in [
        "near", "below", "above", "leftOf", "rightOf", "inside", "ancestor",
    ] {
        all.push(json!({"id": "other", relation: inner}));
        all.push(json!({"anchor": {relation: inner}, "index": 0}));
    }
    all
}

#[test]
fn a_declared_secret_is_masked_wherever_the_selector_holds_it() {
    let said = selectors(SECRET);
    let mut walked = 0;
    for (selector, masked) in said.iter().zip(selectors("***")) {
        let read = |v: &Value| serde_json::from_value::<Selector>(v.clone()).expect("a selector");
        let mut e = saying("email");
        e.selector = Some(read(selector));
        assert!(all_of(&e).contains(SECRET), "{selector}");
        let e = e.without_secret(SECRET);
        assert_eq!(e.selector, Some(read(&masked)), "{selector}");
        walked += 1;
    }
    assert_eq!(walked, 24);
}

#[test]
fn a_reading_that_names_the_secret_is_masked_and_keeps_its_facts() {
    let mut walked = 0;
    for said in SAID {
        let mut body = serde_json::to_value(read(said)).expect("json");
        body["focusJudged"] = "elsewhere".into();
        let read: TypedRead = serde_json::from_value(body).expect("a reading");
        let read = typed_without_secret(read, SECRET);
        assert_eq!(read.why(), Some("the focus was in textField \"***\""));
        assert_eq!(read.focus_judged(), Some(FocusJudged::Elsewhere));
        walked += 1;
    }
    assert_eq!(walked, 3);
}
