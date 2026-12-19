use serde_json::{Value, json};
use smix_error::{Cause, FailureCode};
use smix_selector_resolver::json::Query;

use super::fill_identifier;
use crate::binding::BindingFailure;
use crate::shared_name::tests::{el, field, screens_by_shared_name, screens_by_withheld_name};

fn screen(children: Vec<Value>) -> String {
    let mut root = el("cell", "", "", children);
    root["bounds"] = json!({"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0});
    root.to_string()
}

fn asked(children: Vec<Value>, selector: Value) -> Result<Option<String>, BindingFailure> {
    fill_identifier(&screen(children), &selector.to_string(), false)
}

fn refusal(children: Vec<Value>, selector: Value) -> BindingFailure {
    let said = asked(children, selector.clone());
    let Err(failure) = said else {
        panic!("{selector} was not refused: {said:?}");
    };
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    assert_eq!(failure.cause, Cause::Flow);
    assert_eq!(
        failure.hint.as_deref(),
        Some(
            "give the text field an identifier that no other element carries, and fill by that \
             identifier"
        )
    );
    failure
}

/// A frame "a" beside its input, and another row whose input is "a".
fn two_rows() -> Vec<Value> {
    vec![
        el("image", "a", "Pears", vec![]),
        field("", ""),
        field("a", "Apples"),
    ]
}

fn caption_then_field() -> Vec<Value> {
    vec![el("staticText", "a", "Email", vec![]), field("a", "")]
}

#[test]
fn a_frame_whose_identifier_another_rows_field_has_is_refused() {
    let failure = refusal(two_rows(), json!({"label": "Pears"}));
    let first = failure.message.lines().next();
    assert_eq!(
        first,
        Some(
            "FAIL [ELEMENT_NOT_FOUND]: fill: { label=\"Pears\" } matched an element smix does not \
             read as a text field, and another element carries its identifier \"a\" too. This SDK \
             taps and names a field by its identifier alone, so the text could go to another \
             field. Nothing was tapped or typed"
        )
    );
    assert!(failure.message.contains("Apples"), "{}", failure.message);
}

/// The resolver picks these before a field with the same identifier, so the
/// field's own identifier matches them alone.
#[test]
fn a_button_with_the_fields_identifier_is_named_as_what_was_matched() {
    for (kind, word) in [
        ("button", "button"),
        ("link", "link"),
        ("cell", "cell"),
        ("tab", "tab"),
        ("menuItem", "menu item"),
    ] {
        let mut node = el("button", "a", "Clear", vec![]);
        node["rawType"] = kind.into();
        let failure = refusal(vec![field("a", "Name"), node], json!({"id": "a"}));
        assert_eq!(
            failure.message.lines().next(),
            Some(&*format!(
                "FAIL [ELEMENT_NOT_FOUND]: fill: {{ id=\"a\" }} matched a {word}, and another \
                 element carries the {word}'s identifier \"a\" too. This SDK taps and names a \
                 field by its identifier alone, so the tap could go to the {word} and the text to \
                 another field. Nothing was tapped or typed"
            ))
        );
    }
}

#[test]
fn a_secrets_refusal_shows_the_identifier_and_nothing_else_of_the_screen() {
    let failure = fill_identifier(&screen(two_rows()), r#"{"label":"Pears"}"#, true).unwrap_err();
    let said = &failure.message;
    assert!(
        said.contains("fill: the selector matched an element smix does not read as a text field"),
        "{said}"
    );
    assert!(
        !said.contains("Pears") && !said.contains("Apples"),
        "{said}"
    );

    let beside_a_button = vec![field("a", "Name"), el("button", "a", "Clear", vec![])];
    let failure = fill_identifier(&screen(beside_a_button), r#"{"id":"a"}"#, true).unwrap_err();
    let said = &failure.message;
    assert!(
        said.contains("the selector matched a button") && said.contains("identifier \"a\" too"),
        "{said}"
    );
    assert!(!said.contains("Name") && !said.contains("Clear"), "{said}");
}

#[test]
fn a_match_that_is_no_field_is_refused_when_its_identifier_is_anothers_too() {
    let wrapper = || el("cell", "a", "", vec![field("", "")]);
    let caption = || el("staticText", "a", "Email", vec![]);
    for (children, selector) in [
        // a frame, and its own input with the same identifier
        (
            vec![el("image", "a", "Pears", vec![]), field("a", "")],
            json!({"label": "Pears"}),
        ),
        (caption_then_field(), json!({"label": "Email"})),
        (caption_then_field(), json!({"id": "a", "nth": 0})),
        (caption_then_field(), json!({"id": "a", "first": true})),
        (vec![caption(), wrapper()], json!({"label": "Email"})),
        // neither is read as a field
        (
            vec![caption(), el("cell", "a", "", vec![])],
            json!({"id": "a"}),
        ),
    ] {
        refusal(children, selector);
    }
}

#[test]
fn a_fill_that_matches_the_field_too_or_whose_name_is_its_own_goes_on() {
    let labelled = |role| el(role, "a", "Quantity", vec![]);
    for (children, selector) in [
        (caption_then_field(), json!({"id": "a"})),
        (caption_then_field(), json!({"id": "a", "nth": 1})),
        (vec![el("cell", "a", "", vec![])], json!({"id": "a"})),
        (
            vec![
                el("cell", "a", "Row", vec![field("a", "")]),
                el("staticText", "a", "", vec![]),
            ],
            json!({"label": "Row"}),
        ),
        // a cell or a link that holds the field
        (
            vec![el("cell", "a", "", vec![field("a", "")])],
            json!({"id": "a"}),
        ),
        (
            vec![
                el("link", "a", "", vec![field("", "")]),
                el("staticText", "a", "", vec![]),
            ],
            json!({"id": "a"}),
        ),
        (
            vec![
                el("cell", "a", "Row", vec![]),
                field("a", ""),
                field("a", ""),
            ],
            json!({"label": "Row"}),
        ),
        // two rows with one label and one identifier: the second one's field matched
        (
            vec![labelled("staticText"), field("", ""), labelled("textField")],
            json!({"label": "Quantity"}),
        ),
    ] {
        let said = asked(children, selector.clone());
        assert_eq!(said, Ok(Some("a".into())), "{selector}");
    }
}

#[test]
fn a_miss_is_none_and_a_match_without_an_identifier_is_empty() {
    assert_eq!(asked(two_rows(), json!({"id": "b"})), Ok(None));
    let unnamed = vec![el("cell", "", "Pears", vec![]), field("", "")];
    assert_eq!(
        asked(unnamed, json!({"label": "Pears"})),
        Ok(Some(String::new()))
    );
}

#[test]
fn json_that_does_not_parse_is_told_in_the_resolvers_words() {
    for (tree, selector, words) in [
        ("not json", r#"{"id":"a"}"#, "invalid tree JSON: "),
        (&*screen(vec![]), "{bad", "invalid selector JSON: "),
    ] {
        let failure = fill_identifier(tree, selector, false).unwrap_err();
        assert_eq!(failure.code, FailureCode::DriverError);
        assert!(failure.message.starts_with(words), "{}", failure.message);
    }
}

#[test]
fn the_identifier_is_always_the_first_the_resolver_gives() {
    let shared = screens_by_shared_name().into_iter().map(|(w, c, _)| (w, c));
    let withheld = screens_by_withheld_name()
        .into_iter()
        .map(|(w, c, _)| (w, c));
    let (mut went_on, mut refused) = (0, 0);
    for (what, children) in shared.chain(withheld) {
        let tree = screen(children);
        for selector in [
            json!({"id": "a"}),
            json!({"id": "a", "nth": 0}),
            json!({"id": "a", "last": true}),
            json!({"label": "A"}),
            json!({"role": "textField"}),
            json!({"role": "cell"}),
        ] {
            let selector = selector.to_string();
            match fill_identifier(&tree, &selector, false) {
                Ok(identifier) => {
                    let first = Query::parse(&tree, &selector).unwrap().identifiers();
                    assert_eq!(identifier.as_ref(), first.first(), "{what}: {selector}");
                    went_on += usize::from(identifier.is_some());
                }
                Err(failure) => {
                    assert_eq!(failure.code, FailureCode::ElementNotFound, "{what}");
                    refused += 1;
                }
            }
        }
    }
    assert!(went_on > 0 && refused > 0, "{went_on} {refused}");
}
