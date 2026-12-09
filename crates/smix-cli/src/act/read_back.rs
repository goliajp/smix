//! What the host reads after an act, and what that says about the act.

use crate::outcome::{Fields, Verified};
use smix_driver::ActVerdict;
use smix_screen::{A11yNode, Role};
use smix_selector_resolver::failure::ExpectationFailure;

/// A touch's hit check as a result's `verified`: the point aimed at was
/// inside the element aimed at.
pub(crate) fn hit_check(verdict: &ActVerdict) -> Verified {
    match verdict {
        ActVerdict::Confirmed => Verified::read_as_asked(verdict),
        ActVerdict::Missed(why) | ActVerdict::Unconfirmable(why) => Verified::No(why.clone()),
    }
}

/// What the runner's answer to a back press says of the screen. The runner
/// names the reading that settled it: only a title or a screen it saw
/// change is the press seen to have gone back.
pub(crate) fn back_seen(settled_by: Option<&str>) -> Verified {
    match settled_by {
        Some("titleChanged" | "screenChanged") => Verified::read_as_asked(&settled_by),
        Some(other) => Verified::No(format!(
            "the runner did not see the screen change after the back press: it settled by {other}"
        )),
        None => Verified::No("the runner did not say what it saw after the back press".into()),
    }
}

/// The verdict on a scroll that returned: the loop's last look found the
/// target, and a look by OCR finds a text frame, not an element.
pub(crate) fn scrolled_to(by_ocr: bool) -> Verified {
    if by_ocr {
        Verified::No(
            "the target was found by OCR: a text frame on the screen, not an element whose \
             place in the tree says it is wholly in view"
                .into(),
        )
    } else {
        Verified::read_as_asked(&by_ocr)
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
    if node.placeholder_value.as_deref() == Some(held) {
        return unverified(
            Some(Held { chars: 0 }),
            "the field reads back its placeholder, which it shows while it holds nothing".into(),
        );
    }
    let (read, wanted) = (held.chars().count(), typed.chars().count());
    let held_as = Some(Held { chars: read });
    if texts.contains(&Some(typed)) {
        return (held_as, Verified::read_as_asked(held));
    }
    if let Some(role) = node.role.filter(|role| !takes_text(*role)) {
        return unverified(
            held_as,
            format!(
                "what {selector} matches after typing is not an input field ({}), so what \
                 the field holds was not compared",
                role.as_str()
            ),
        );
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
        format!("the field reads back {read} characters that are not the {wanted} typed"),
    )
}

/// Which roles are fields text is typed into. Every role is named, so a
/// role added to `Role` does not compile here until it is put on a side.
fn takes_text(role: Role) -> bool {
    match role {
        Role::TextField | Role::SecureTextField | Role::SearchField => true,
        Role::Button
        | Role::Link
        | Role::Switch
        | Role::Toggle
        | Role::CheckBox
        | Role::Radio
        | Role::Image
        | Role::StaticText
        | Role::Tab
        | Role::TabBar
        | Role::NavigationBar
        | Role::Cell
        | Role::Alert
        | Role::Dialog
        | Role::Slider
        | Role::ProgressBar
        | Role::Picker
        | Role::Menu
        | Role::MenuItem
        | Role::ScrollView
        | Role::SegmentedControl
        | Role::Table
        | Role::CollectionView
        | Role::WebView
        | Role::Keyboard => false,
    }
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
        Ok(tree) => (
            Some(Keyboard { keyboard: false }),
            Verified::read_as_asked(&tree),
        ),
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

/// What the lists read before and after a popup's button was pressed say
/// about the popup. An id is a place in the list: a popup is told from the
/// others by its title, and it is gone when no popup listed afterwards
/// carries that title, under any id.
pub(crate) fn popup_gone(
    pressed: &str,
    before: Result<Vec<Listed>, ExpectationFailure>,
    after: Result<Vec<Listed>, ExpectationFailure>,
) -> (Option<Popups>, Option<Popups>, Verified) {
    let ids = |list: &[Listed]| Popups {
        popups: list.iter().map(|(id, _)| id.clone()).collect(),
    };
    let before = match before {
        Err(e) => {
            return (
                None,
                match after {
                    Ok(after) => Some(ids(&after)),
                    Err(_) => None,
                },
                Verified::No(format!(
                    "the popups could not be listed before the button was pressed, so \
                     the popup's leaving cannot be told: {}",
                    e.message
                )),
            );
        }
        Ok(before) => before,
    };
    let was = Some(ids(&before));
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
        Some(title) if after.iter().any(|(_, t)| t == title) => Verified::No(format!(
            "a popup titled {title:?} is still listed after {pressed} was pressed"
        )),
        Some(_) => Verified::read_as_asked(&after),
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
            Verified::Yes(_) => panic!("verified"),
        }
    }

    #[test]
    fn a_field_holding_what_was_typed_is_verified_by_value_or_by_text() {
        for node in [field(Some("ada"), None), field(None, Some("ada"))] {
            let (held, verified) = typed_read_back("id:name", Ok(Some(node)), "ada");
            assert_eq!(held, Some(Held { chars: 3 }));
            assert_eq!(verified, Verified::read_in_a_test());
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
    fn a_placeholder_read_back_is_an_empty_field() {
        let hint = node(serde_json::json!({ "value": "Email", "placeholderValue": "Email" }));
        let (held, verified) = typed_read_back("id:f", Ok(Some(hint)), "Email");
        assert_eq!(held, Some(Held { chars: 0 }));
        assert!(why(&verified).contains("placeholder"));
    }

    #[test]
    fn what_is_not_an_input_field_is_not_compared_as_one() {
        let label = node(serde_json::json!({ "role": "staticText", "value": "Email address" }));
        let (held, verified) = typed_read_back("text:Email", Ok(Some(label)), "ada");
        assert_eq!(held, Some(Held { chars: 13 }));
        let said = why(&verified);
        assert!(
            said.contains("text:Email") && said.contains("not an input field (staticText)"),
            "{said}"
        );
        for role in ["textField", "secureTextField", "searchField"] {
            let field = node(serde_json::json!({ "role": role, "value": "ad" }));
            let (_, verified) = typed_read_back("id:f", Ok(Some(field)), "ada");
            assert!(why(&verified).contains("2 characters"), "{role}");
        }
    }

    #[test]
    fn only_a_screen_the_runner_saw_change_is_a_back_press_verified() {
        for seen in ["titleChanged", "screenChanged"] {
            assert_eq!(back_seen(Some(seen)), Verified::read_in_a_test(), "{seen}");
        }
        let mut unseen = 0;
        for word in ["noIdentity", "sustainedAbsence", "gaveUp", "anything else"] {
            assert!(why(&back_seen(Some(word))).contains(word));
            unseen += 1;
        }
        assert_eq!(unseen, 4);
        assert!(why(&back_seen(None)).contains("did not say"));
    }

    #[test]
    fn a_target_found_by_ocr_is_not_a_scroll_verified() {
        assert_eq!(scrolled_to(false), Verified::read_in_a_test());
        assert!(why(&scrolled_to(true)).contains("OCR"));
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
            (
                Some(Keyboard { keyboard: false }),
                Verified::read_in_a_test()
            )
        );
    }

    #[test]
    fn a_popup_is_gone_when_its_place_is_empty_or_holds_another() {
        let listed = |rows: &[(&str, &str)]| -> Vec<Listed> {
            rows.iter()
                .map(|(id, title)| (id.to_string(), title.to_string()))
                .collect()
        };
        let before = || {
            Ok(listed(&[
                ("popup-1", "Allow camera?"),
                ("popup-2", "Allow mic?"),
            ]))
        };
        let (was, now, verified) = popup_gone("popup-1", before(), Ok(listed(&[])));
        assert_eq!(was.expect("listed").popups, ["popup-1", "popup-2"]);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        assert_eq!(verified, Verified::read_in_a_test());

        let next = listed(&[("popup-1", "Allow mic?")]);
        assert_eq!(
            popup_gone("popup-1", before(), Ok(next)).2,
            Verified::read_in_a_test()
        );

        let same = listed(&[("popup-1", "Allow camera?")]);
        let (_, _, verified) = popup_gone("popup-1", before(), Ok(same));
        assert!(why(&verified).contains("still listed"));

        let (_, _, verified) = popup_gone("popup-9", before(), Ok(listed(&[])));
        assert!(why(&verified).contains("was not in the list"));
    }

    #[test]
    fn a_popup_pushed_to_another_place_in_the_list_is_not_gone() {
        let at = |id: &str, title: &str| (id.to_string(), title.to_string());
        let before = Ok(vec![at("popup-1", "Allow camera?")]);
        let after = Ok(vec![
            at("popup-1", "Allow location?"),
            at("popup-2", "Allow camera?"),
        ]);
        let (_, now, verified) = popup_gone("popup-1", before, after);
        assert_eq!(now.expect("listed").popups, ["popup-1", "popup-2"]);
        assert!(why(&verified).contains("still listed"));
    }

    #[test]
    fn a_list_that_could_not_be_read_before_the_press_is_named() {
        let unread = || {
            Err(ExpectationFailure::new(FailureInit {
                message: "busy".into(),
                ..Default::default()
            }))
        };
        let (was, now, verified) = popup_gone("popup-1", unread(), Ok(vec![]));
        assert_eq!(was, None);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        let said = why(&verified);
        assert!(said.contains("before") && said.contains("busy"), "{said}");
        assert_eq!(popup_gone("popup-1", unread(), unread()).1, None);
    }
}
