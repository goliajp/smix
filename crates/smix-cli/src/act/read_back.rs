//! What the host reads after an act, and what that says about the act.

use crate::outcome::{Fields, Verified};
use smix_driver::ActVerdict;
use smix_screen::A11yNode;
use smix_selector_resolver::failure::ExpectationFailure;

/// A touch's hit check as a result's `verified`: the point aimed at was
/// inside the element aimed at.
pub(crate) fn hit_check(verdict: &ActVerdict) -> Verified {
    match verdict {
        ActVerdict::Confirmed => Verified::Yes,
        ActVerdict::Missed(why) | ActVerdict::Unconfirmable(why) => Verified::No(why.clone()),
    }
}

/// How much a field held when it was read after typing.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    chars: usize,
}
impl Fields for Held {}

/// What a masked field shows for each character it holds.
const BULLETS: [char; 2] = ['\u{2022}', '\u{25CF}'];

/// The field read after `typed` went into it.
///
/// The text read never goes into the result, only its length: what a field
/// holds after a password was typed into it is the password, or most of it.
pub(crate) fn typed_read_back(
    selector: &str,
    read: Result<Option<A11yNode>, ExpectationFailure>,
    typed: &str,
) -> (Option<Held>, Verified) {
    let unverified = |held, why: String| (held, Verified::No(why));
    let node = match read {
        Err(e) => {
            let e = e.without_secret(typed);
            return unverified(
                None,
                format!("the field could not be read after typing: {}", e.message),
            );
        }
        Ok(None) => {
            return unverified(
                None,
                format!("nothing matches {selector} after typing, so the field could not be read"),
            );
        }
        Ok(Some(node)) => node,
    };
    let texts = [node.value.as_deref(), node.text.as_deref()];
    let Some(held) = texts.into_iter().flatten().next() else {
        return unverified(None, "the field has no value the tree can read".into());
    };
    let (read, wanted) = (held.chars().count(), typed.chars().count());
    let held_as = Some(Held { chars: read });
    if texts.contains(&Some(typed)) {
        return (held_as, Verified::Yes);
    }
    if read > 0 && held.chars().all(|c| BULLETS.contains(&c)) {
        return unverified(
            held_as,
            format!(
                "the field hides what it holds: it reads back as {read} dots after \
                 {wanted} characters were typed"
            ),
        );
    }
    unverified(
        held_as,
        format!(
            "the field reads back {read} characters that are not the {wanted} typed; \
             the app may have reformatted or rejected some of them"
        ),
    )
}

/// Whether a software keyboard shows.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Keyboard {
    keyboard: bool,
}
impl Fields for Keyboard {}

fn has_keyboard(node: &A11yNode) -> bool {
    smix_screen::is_keyboard(node) || node.children.iter().any(has_keyboard)
}

/// The tree read after the keyboard was told to go.
pub(crate) fn keyboard_gone(
    read: Result<A11yNode, ExpectationFailure>,
) -> (Option<Keyboard>, Verified) {
    match read {
        Err(e) => (
            None,
            Verified::No(format!(
                "the screen could not be read after the keyboard was told to go: {}",
                e.message
            )),
        ),
        Ok(tree) if has_keyboard(&tree) => (
            Some(Keyboard { keyboard: true }),
            Verified::No("a keyboard is still in the tree read afterwards".into()),
        ),
        Ok(_) => (Some(Keyboard { keyboard: false }), Verified::Yes),
    }
}

/// The system popups listed at one moment, by id.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Popups {
    popups: Vec<String>,
}
impl Fields for Popups {}

/// A listed popup: its id and its title.
pub(crate) type Listed = (String, String);

/// What the list read after a popup's button was pressed says about the
/// popup. An id is a place in the list, so a popup that took the pressed
/// one's place is told from it by its title.
pub(crate) fn popup_gone(
    pressed: &str,
    before: &[Listed],
    after: Result<Vec<Listed>, ExpectationFailure>,
) -> (Popups, Option<Popups>, Verified) {
    let ids = |list: &[Listed]| Popups {
        popups: list.iter().map(|(id, _)| id.clone()).collect(),
    };
    let was = ids(before);
    let after = match after {
        Err(e) => {
            return (
                was,
                None,
                Verified::No(format!(
                    "the popups could not be listed after the button was pressed: {}",
                    e.message
                )),
            );
        }
        Ok(after) => after,
    };
    let title = before
        .iter()
        .find(|(id, _)| id == pressed)
        .map(|(_, title)| title);
    let verified = match title {
        None => Verified::No(format!(
            "{pressed} was not in the list read before the press, so its leaving cannot be told"
        )),
        Some(title) if after.iter().any(|(id, t)| id == pressed && t == title) => Verified::No(
            format!("a popup {pressed} titled {title:?} is still listed after the press"),
        ),
        Some(_) => Verified::Yes,
    };
    (was, Some(ids(&after)), verified)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_selector_resolver::failure::FailureInit;

    /// A node as a runner sends one, with `more` over the plain fields.
    fn node(more: serde_json::Value) -> A11yNode {
        let mut wire = serde_json::json!({
            "rawType": "other", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}, "children": []
        });
        let (Some(wire_fields), Some(more)) = (wire.as_object_mut(), more.as_object()) else {
            panic!("a node is an object");
        };
        wire_fields.extend(more.clone());
        serde_json::from_value(wire).expect("the runner's shape")
    }

    fn field(value: Option<&str>, text: Option<&str>) -> A11yNode {
        node(serde_json::json!({ "value": value, "text": text }))
    }

    fn why(verified: &Verified) -> &str {
        match verified {
            Verified::No(why) => why,
            Verified::Yes => panic!("verified"),
        }
    }

    #[test]
    fn a_field_holding_what_was_typed_is_verified_by_value_or_by_text() {
        for node in [field(Some("ada"), None), field(None, Some("ada"))] {
            let (held, verified) = typed_read_back("id:name", Ok(Some(node)), "ada");
            assert_eq!(held, Some(Held { chars: 3 }));
            assert_eq!(verified, Verified::Yes);
        }
    }

    #[test]
    fn a_field_holding_something_else_says_how_much_and_never_what() {
        let (held, verified) =
            typed_read_back("id:pw", Ok(Some(field(Some("hunter"), None))), "hunter2");
        assert_eq!(held, Some(Held { chars: 6 }));
        let said = why(&verified);
        assert!(
            said.contains("6 characters") && said.contains("the 7 typed"),
            "{said}"
        );
        assert!(!said.contains("hunter"), "{said}");

        let dots = "\u{2022}".repeat(7);
        let (held, verified) =
            typed_read_back("id:pw", Ok(Some(field(Some(&dots), None))), "hunter2");
        assert_eq!(held, Some(Held { chars: 7 }));
        assert!(why(&verified).contains("7 dots after 7 characters"));
    }

    #[test]
    fn a_field_that_cannot_be_read_is_not_verified() {
        let (held, verified) = typed_read_back("text:Email", Ok(None), "a@b.c");
        assert_eq!(held, None);
        assert!(why(&verified).contains("nothing matches text:Email"));

        let (_, verified) = typed_read_back("id:f", Ok(Some(field(None, None))), "x");
        assert!(why(&verified).contains("no value"));

        let failure = ExpectationFailure::new(FailureInit {
            message: "the runner said hunter2 twice".into(),
            ..Default::default()
        });
        let (held, verified) = typed_read_back("id:f", Err(failure), "hunter2");
        assert_eq!(held, None);
        let said = why(&verified);
        assert!(said.contains("could not be read"), "{said}");
        assert!(!said.contains("hunter2"), "{said}");
    }

    #[test]
    fn a_keyboard_anywhere_in_the_tree_is_a_keyboard_still_up() {
        let keyboard = node(serde_json::json!({ "rawType": "keyboard" }));
        let window = node(serde_json::json!({
            "children": [node(serde_json::json!({ "children": [keyboard] }))]
        }));
        let (after, verified) = keyboard_gone(Ok(window));
        assert_eq!(after, Some(Keyboard { keyboard: true }));
        assert!(why(&verified).contains("still"));
        assert_eq!(
            keyboard_gone(Ok(node(serde_json::json!({})))),
            (Some(Keyboard { keyboard: false }), Verified::Yes)
        );
    }

    #[test]
    fn a_popup_is_gone_when_its_place_is_empty_or_holds_another() {
        let listed = |rows: &[(&str, &str)]| -> Vec<Listed> {
            rows.iter()
                .map(|(id, title)| (id.to_string(), title.to_string()))
                .collect()
        };
        let before = listed(&[("popup-1", "Allow camera?"), ("popup-2", "Allow mic?")]);
        let (was, now, verified) = popup_gone("popup-1", &before, Ok(listed(&[])));
        assert_eq!(was.popups, ["popup-1", "popup-2"]);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        assert_eq!(verified, Verified::Yes);

        let next = listed(&[("popup-1", "Allow mic?")]);
        assert_eq!(popup_gone("popup-1", &before, Ok(next)).2, Verified::Yes);

        let same = listed(&[("popup-1", "Allow camera?")]);
        let (_, _, verified) = popup_gone("popup-1", &before, Ok(same));
        assert!(why(&verified).contains("still listed"));

        let (_, _, verified) = popup_gone("popup-9", &before, Ok(listed(&[])));
        assert!(why(&verified).contains("was not in the list"));
    }
}
