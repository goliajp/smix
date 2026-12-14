//! What the host reads after an act, and what that says about the act.

use crate::outcome::{Fields, Verified, looked};
use smix_driver::{ActVerdict, looked::Unverified};
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_screen::{A11yNode, Role};
use smix_selector_resolver::failure::ExpectationFailure;
use std::future::Future;

/// A touch's hit check as a result's `verified`: the point aimed at was
/// inside the element aimed at.
pub(crate) fn hit_check(verdict: &ActVerdict) -> Verified {
    match verdict {
        ActVerdict::Confirmed => Verified::read_as_asked(verdict),
        ActVerdict::Missed(why) => Unverified::differs_allowed_by(
            "SMIX_TAP_HIT_MISMATCH=warn",
            FailureCode::TapMissed.usual_cause(),
            ReadValue::flag(false),
            why.clone(),
        )
        .into(),
        ActVerdict::Unconfirmable(why) => Verified::unread(why.clone()),
    }
}

/// What the runner's answer to a back press says of the screen. The runner
/// names the reading that settled it: only a title or a screen it saw
/// change is the press seen to have gone back.
pub(crate) fn back_seen(settled_by: Option<&str>) -> Verified {
    match settled_by {
        Some("titleChanged" | "screenChanged") => Verified::read_as_asked(&settled_by),
        Some(other) => Verified::unread(format!(
            "the runner did not see the screen change after the back press: it settled by {other}"
        )),
        None => Verified::unread("the runner did not say what it saw after the back press"),
    }
}

/// The verdict on a scroll that returned: the loop's last look found the
/// target, and a look by OCR finds a text frame, not an element.
pub(crate) fn scrolled_to(by_ocr: bool) -> Verified {
    if by_ocr {
        Verified::unread(
            "the target was found by OCR: a text frame on the screen, not an element whose \
             place in the tree says it is wholly in view",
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
    read: Result<(Option<A11yNode>, looked::Ended), ExpectationFailure>,
    typed: &str,
) -> (Option<Held>, Verified) {
    let node = match read {
        Err(e) => {
            let e = e.without_secret(typed);
            return (
                None,
                Verified::unread(format!(
                    "the field could not be read after typing: {}",
                    e.message
                )),
            );
        }
        Ok((None, _)) => {
            return (
                None,
                Verified::unread(format!(
                    "nothing matches {selector} after typing, so the field could not be read"
                )),
            );
        }
        Ok((Some(node), ended)) => (node, ended),
    };
    let (node, ended) = node;
    let Some((held, instead)) = held_instead(&node, typed) else {
        return (
            None,
            Verified::unread("the field has no value the tree can read"),
        );
    };
    let (read, wanted) = (held.chars().count(), typed.chars().count());
    let held_as = Some(Held { chars: read });
    match instead {
        None => (held_as, Verified::read_as_asked(held)),
        Some(Instead::Placeholder) => {
            let empty =
                "the field reads back its placeholder, which it shows while it holds nothing";
            let verified = if typed.is_empty() {
                Verified::unread(empty)
            } else {
                Unverified::as_it_ended(
                    ended,
                    FailureCode::AssertionFailed.usual_cause(),
                    ReadValue::chars(0),
                    format_args!("{empty},"),
                )
                .into()
            };
            (Some(Held { chars: 0 }), verified)
        }
        Some(Instead::NotAField(role)) => (
            held_as,
            Verified::unread(format!(
                "what {selector} matches after typing is not an input field ({}), so what \
                 the field holds was not compared",
                role.as_str()
            )),
        ),
        Some(Instead::Hidden) => (
            held_as,
            Verified::unread(format!(
                "the field hides what it holds: it reads back as {read} dots after \
                 {wanted} characters were typed"
            )),
        ),
        Some(Instead::OtherText) => (
            held_as,
            Unverified::as_it_ended(
                ended,
                FailureCode::AssertionFailed.usual_cause(),
                ReadValue::chars(read),
                format_args!(
                    "the field reads back {read} characters that are not the {wanted} typed,"
                ),
            )
            .into(),
        ),
    }
}

/// What a field read after typing holds in place of the text typed.
enum Instead {
    Placeholder,
    NotAField(Role),
    Hidden,
    OtherText,
}

/// The text `node` holds and what it is in place of `typed`, `None` inside
/// when it is `typed`; `None` when the node has no text to read.
fn held_instead<'a>(node: &'a A11yNode, typed: &str) -> Option<(&'a str, Option<Instead>)> {
    let texts = [node.value.as_deref(), node.text.as_deref()];
    let held = texts.into_iter().flatten().next()?;
    let instead = if node.placeholder_value.as_deref() == Some(held) {
        Some(Instead::Placeholder)
    } else if texts.contains(&Some(typed)) {
        None
    } else if let Some(role) = node.role.filter(|role| !role.takes_text()) {
        Some(Instead::NotAField(role))
    } else if !held.is_empty() && held.chars().all(|c| BULLETS.contains(&c)) {
        Some(Instead::Hidden)
    } else {
        Some(Instead::OtherText)
    };
    Some((held, instead))
}

/// The field read after `typed` went into it, with `look`, until it has
/// come to rest. An app that keeps the field's value itself writes it a
/// moment after the keys went in, so an empty field, its placeholder and
/// the start of the text are looked at for the bound; other text is the
/// answer once two looks in a row read it, since a field that reformats
/// what it is given goes on reading so. The text typed is the answer at
/// two looks in a row too: such an app can write its old value back after
/// one look has read the keys.
pub(crate) async fn field_after_typing<Fut>(
    look: impl FnMut() -> Fut,
    typed: &str,
) -> Result<looked::Looked<(Option<A11yNode>, looked::Ended)>, ExpectationFailure>
where
    Fut: Future<Output = Result<Option<A11yNode>, ExpectationFailure>>,
{
    fn held<'a>(read: &'a Option<A11yNode>, typed: &str) -> Option<(&'a str, Option<Instead>)> {
        read.as_ref().and_then(|node| held_instead(node, typed))
    }
    let as_typed = |read: &Option<A11yNode>| matches!(held(read, typed), Some((_, None)));
    let answered = |read: &Option<A11yNode>| match held(read, typed) {
        Some((_, Some(Instead::Placeholder))) => typed.is_empty(),
        Some((_, Some(Instead::OtherText))) | Some((_, None)) => false,
        Some((_, Some(Instead::NotAField(_) | Instead::Hidden))) | None => true,
    };
    let on_its_way = |read: &Option<A11yNode>| match held(read, typed) {
        Some((_, Some(Instead::Placeholder))) => true,
        Some((text, Some(Instead::OtherText))) => typed.starts_with(text),
        Some((_, Some(Instead::NotAField(_) | Instead::Hidden))) | Some((_, None)) | None => false,
    };
    let same = |a: &Option<A11yNode>, b: &Option<A11yNode>| {
        held(a, typed).map(|(text, _)| text) == held(b, typed).map(|(text, _)| text)
    };
    looked::until_kept_or_settled(look, as_typed, answered, on_its_way, same).await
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
                Verified::unread(format!(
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
                Verified::unread(format!(
                    "the popups could not be listed after the button was pressed: {}",
                    e.message
                )),
            );
        }
        Ok(after) => after,
    };
    let verified = match before.iter().find(|(id, _)| id == pressed) {
        None => Verified::unread(format!(
            "{pressed} was not in the list read before the press, so its leaving cannot be told"
        )),
        Some((_, title)) if titled(Some(title), &after) => Verified::differs(
            Cause::Device,
            ReadValue::flag(true),
            looked::for_the_bound(format_args!(
                "a popup titled {title:?} is still listed after {pressed} was pressed,"
            )),
        ),
        Some(_) => Verified::read_as_asked(&after),
    };
    (was, Some(ids(&after)), verified)
}

/// The title of the popup `pressed` names in the list read before the
/// press; `None` where that list was not read or does not have it, and
/// there is then nothing whose leaving could be looked for.
pub(crate) fn title_of<'a, E>(
    pressed: &str,
    before: &'a Result<Vec<Listed>, E>,
) -> Option<&'a str> {
    let before = before.as_ref().ok()?;
    let (_, title) = before.iter().find(|(id, _)| id == pressed)?;
    Some(title)
}

/// Whether a popup with this title is in the list.
pub(crate) fn titled(title: Option<&str>, list: &[Listed]) -> bool {
    title.is_some_and(|title| list.iter().any(|(_, t)| t == title))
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

    /// The verdict on a field last read when the bound had passed.
    fn read_back(
        selector: &str,
        read: Result<Option<A11yNode>, ExpectationFailure>,
        typed: &str,
    ) -> (Option<Held>, Verified) {
        let read = read.map(|node| (node, looked::Ended::Bound));
        typed_read_back(selector, read, typed)
    }

    #[test]
    fn other_text_is_said_as_the_looking_ended() {
        let other = |ended| Ok((Some(field(Some("HUNTER2"), None)), ended));
        let (held, verified) = typed_read_back("id:pw", other(looked::Ended::Settled), "hunter2");
        assert_eq!(held, Some(Held { chars: 7 }));
        assert_eq!(
            verified.read_outcome(),
            smix_runner_wire::ReadOutcome::Differs
        );
        assert_eq!(
            verified.clone().split().unwrap_err().whose(),
            Some(Cause::App)
        );
        assert_eq!(
            why(&verified),
            "the field reads back 7 characters that are not the 7 typed, and read the same at \
             two looks in a row"
        );
        let (_, verified) = typed_read_back("id:pw", other(looked::Ended::Bound), "hunter2");
        assert_eq!(
            verified.read_outcome(),
            smix_runner_wire::ReadOutcome::Unread
        );
        assert_eq!(
            why(&verified),
            "the field reads back 7 characters that are not the 7 typed, after looking until the 3 s bound"
        );
    }

    fn why(verified: &Verified) -> &str {
        verified.why().expect("verified")
    }

    #[test]
    fn a_field_holding_what_was_typed_is_verified_by_value_or_by_text() {
        for node in [field(Some("ada"), None), field(None, Some("ada"))] {
            let (held, verified) = read_back("id:name", Ok(Some(node)), "ada");
            assert_eq!(held, Some(Held { chars: 3 }));
            assert_eq!(verified, Verified::read_in_a_test());
        }
    }

    #[test]
    fn a_field_holding_something_else_says_how_much_and_never_what() {
        let (held, verified) = read_back("id:pw", Ok(Some(field(Some("hunter"), None))), "hunter2");
        assert_eq!(held, Some(Held { chars: 6 }));
        let said = why(&verified);
        assert!(
            said.contains("6 characters") && said.contains("the 7 typed"),
            "{said}"
        );
        assert!(!said.contains("hunter"), "{said}");

        let dots = "\u{2022}".repeat(7);
        let (held, verified) = read_back("id:pw", Ok(Some(field(Some(&dots), None))), "hunter2");
        assert_eq!(held, Some(Held { chars: 7 }));
        assert!(why(&verified).contains("7 dots after 7 characters"));
    }

    #[test]
    fn a_placeholder_read_back_is_an_empty_field() {
        let hint = node(serde_json::json!({ "value": "Email", "placeholderValue": "Email" }));
        let (held, verified) = read_back("id:f", Ok(Some(hint)), "Email");
        assert_eq!(held, Some(Held { chars: 0 }));
        assert!(why(&verified).contains("placeholder"));
    }

    #[test]
    fn what_is_not_an_input_field_is_not_compared_as_one() {
        let label = node(serde_json::json!({ "role": "staticText", "value": "Email address" }));
        let (held, verified) = read_back("text:Email", Ok(Some(label)), "ada");
        assert_eq!(held, Some(Held { chars: 13 }));
        let said = why(&verified);
        assert!(
            said.contains("text:Email") && said.contains("not an input field (staticText)"),
            "{said}"
        );
        for role in ["textField", "secureTextField", "searchField"] {
            let field = node(serde_json::json!({ "role": role, "value": "ad" }));
            let (_, verified) = read_back("id:f", Ok(Some(field)), "ada");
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
        let (held, verified) = read_back("text:Email", Ok(None), "a@b.c");
        assert_eq!(held, None);
        assert!(why(&verified).contains("nothing matches text:Email"));

        let (_, verified) = read_back("id:f", Ok(Some(field(None, None))), "x");
        assert!(why(&verified).contains("no value"));

        let failure = ExpectationFailure::new(FailureInit {
            message: "the runner said hunter2 twice".into(),
            ..FailureInit::caused_by(smix_error::FailureCode::DriverError.usual_cause())
        });
        let (held, verified) = read_back("id:f", Err(failure), "hunter2");
        assert_eq!(held, None);
        let said = why(&verified);
        assert!(said.contains("could not be read"), "{said}");
        assert!(!said.contains("hunter2"), "{said}");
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
                ..FailureInit::caused_by(smix_error::FailureCode::DriverError.usual_cause())
            }))
        };
        let (was, now, verified) = popup_gone("popup-1", unread(), Ok(vec![]));
        assert_eq!(was, None);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        let said = why(&verified);
        assert!(said.contains("before") && said.contains("busy"), "{said}");
        assert_eq!(popup_gone("popup-1", unread(), unread()).1, None);
    }

    #[test]
    fn hit_checks_distinguish_a_miss_from_an_unconfirmable_touch() {
        use smix_runner_wire::ReadOutcome;
        let miss = hit_check(&ActVerdict::Missed("missed".into()));
        assert_eq!(miss.read_outcome(), ReadOutcome::Differs);
        let not = miss.split().unwrap_err();
        assert_eq!(not.allowed_by(), Some("SMIX_TAP_HIT_MISMATCH=warn"));
        assert_eq!(not.whose(), Some(Cause::App));
        assert_eq!(not.read(), Some(&ReadValue::flag(false)));
        let uncertain = hit_check(&ActVerdict::Unconfirmable("unconfirmable".into()));
        assert_eq!(uncertain.read_outcome(), ReadOutcome::Unread);
        assert_eq!(uncertain.split().unwrap_err().whose(), None);
    }

    #[test]
    fn act_mismatches_keep_the_observed_values() {
        let hint = node(serde_json::json!({"value": "Email", "placeholderValue": "Email"}));
        let lists = || Ok(vec![("popup".into(), "Alert".into())]);
        let typed =
            |node| typed_read_back("id:f", Ok((Some(node), looked::Ended::Settled)), "mytext").1;
        let cases = [
            (
                hit_check(&ActVerdict::Missed("missed".into())),
                ReadValue::flag(false),
            ),
            (typed(hint), ReadValue::chars(0)),
            (typed(field(Some("abcd"), None)), ReadValue::chars(4)),
            (
                popup_gone("popup", lists(), lists()).2,
                ReadValue::flag(true),
            ),
        ];
        let mut checked = 0;
        for (verified, read) in cases {
            let not = verified.split().unwrap_err();
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 4);
    }
}
