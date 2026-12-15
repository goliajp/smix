//! What the host reads after an act, and what that says about the act.

use crate::outcome::{Fields, Verified, looked};
use smix_driver::{ActVerdict, looked::Unverified};
use smix_error::{Cause, FailureCode};
use smix_runner_wire::ReadValue;
use smix_selector_resolver::failure::ExpectationFailure;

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

    fn why(verified: &Verified) -> &str {
        verified.why().expect("verified")
    }

    #[test]
    fn a_target_found_by_ocr_is_not_a_scroll_verified() {
        assert_eq!(scrolled_to(false), Verified::read_in_a_test());
        assert!(why(&scrolled_to(true)).contains("OCR"));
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
        let lists = || Ok(vec![("popup".into(), "Alert".into())]);
        let cases = [
            (
                hit_check(&ActVerdict::Missed("missed".into())),
                ReadValue::flag(false),
            ),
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
        assert_eq!(checked, 2);
    }
}
