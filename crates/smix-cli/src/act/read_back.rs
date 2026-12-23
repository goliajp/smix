//! What the host reads after an act, and what that says about the act.

use crate::outcome::looked::{self, AtDeadline};
use crate::outcome::{Fields, Verified};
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
/// carries that title, under any id. `after` is the last list and the one
/// before it; `lost` is how often the popup was read gone and came back.
pub(crate) fn popup_gone(
    pressed: &str,
    before: Result<Vec<Listed>, ExpectationFailure>,
    after: Result<(Vec<Listed>, Option<Vec<Listed>>), ExpectationFailure>,
    lost: Option<u32>,
) -> (Option<Popups>, Option<Popups>, Verified) {
    let ids = |list: &[Listed]| Popups {
        popups: list.iter().map(|(id, _)| id.clone()).collect(),
    };
    let before = match before {
        Err(e) => {
            return (
                None,
                match after {
                    Ok((after, _)) => Some(ids(&after)),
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
    let (after, previous) = match after {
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
        Some((_, title)) if titled(Some(title), &after) => {
            let was_listed = previous.map(|list| titled(Some(title), &list));
            still_listed((pressed, title), was_listed, lost).into()
        }
        Some(_) => Verified::read_as_asked(&after),
    };
    (was, Some(ids(&after)), verified)
}

/// Why a popup listed at the last look is not gone: whether one of its title
/// was listed is what the last two looks are held by, not the whole list.
fn still_listed(
    (pressed, title): (&str, &str),
    was_listed: Option<bool>,
    lost: Option<u32>,
) -> Unverified {
    Unverified::at_the_deadline(
        (&true, was_listed.as_ref()),
        Cause::Device,
        |listed| ReadValue::flag(*listed),
        |at| match (lost, at) {
            (Some(times), at) => looked::and_did_not_stay(
                format_args!(
                    "the popup titled {title:?} was read gone after {pressed} was pressed"
                ),
                times,
                match at {
                    AtDeadline::Same | AtDeadline::OneLook => "it is listed again".to_owned(),
                    AtDeadline::Changed(_) => looked::read_before_then("gone", "listed"),
                },
            ),
            (None, _) => looked::for_the_bound(format_args!(
                "a popup titled {title:?} is still listed after {pressed} was pressed,"
            )),
        },
        |a, b| a == b,
    )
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

    /// [`popup_gone`] with the same list read at the last two looks.
    fn gone(
        pressed: &str,
        before: Result<Vec<Listed>, ExpectationFailure>,
        after: Result<Vec<Listed>, ExpectationFailure>,
    ) -> (Option<Popups>, Option<Popups>, Verified) {
        popup_gone(pressed, before, after.map(|l| (l.clone(), Some(l))), None)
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
        let (was, now, verified) = gone("popup-1", before(), Ok(listed(&[])));
        assert_eq!(was.expect("listed").popups, ["popup-1", "popup-2"]);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        assert_eq!(verified, Verified::read_in_a_test());

        let next = listed(&[("popup-1", "Allow mic?")]);
        assert_eq!(
            gone("popup-1", before(), Ok(next)).2,
            Verified::read_in_a_test()
        );

        let same = listed(&[("popup-1", "Allow camera?")]);
        let (_, _, verified) = gone("popup-1", before(), Ok(same));
        assert!(why(&verified).contains("still listed"));

        let (_, _, verified) = gone("popup-9", before(), Ok(listed(&[])));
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
        let (_, now, verified) = gone("popup-1", before, after);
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
        let (was, now, verified) = gone("popup-1", unread(), Ok(vec![]));
        assert_eq!(was, None);
        assert_eq!(now, Some(Popups { popups: vec![] }));
        let said = why(&verified);
        assert!(said.contains("before") && said.contains("busy"), "{said}");
        assert_eq!(gone("popup-1", unread(), unread()).1, None);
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
            (gone("popup", lists(), lists()).2, ReadValue::flag(true)),
        ];
        let mut checked = 0;
        for (verified, read) in cases {
            let not = verified.split().unwrap_err();
            assert_eq!(not.read(), Some(&read), "{not:?}");
            checked += 1;
        }
        assert_eq!(checked, 2);
    }

    /// The popup pressed, judged on the last two lists.
    fn left(now: &[&str], before_it: Option<&[&str]>, lost: Option<u32>) -> Verified {
        let list = |titles: &[&str]| -> Vec<Listed> {
            let row = |(i, t): (usize, &&str)| (format!("popup-{}", i + 1), (*t).to_owned());
            titles.iter().enumerate().map(row).collect()
        };
        let after = Ok((list(now), before_it.map(list)));
        popup_gone("popup-1", Ok(list(&["Alert"])), after, lost).2
    }

    #[test]
    fn a_popup_still_listed_reads_the_same_at_its_last_two_looks() {
        // the list changed around it and it is still there
        let not = left(&["Alert", "Other"], Some(&["Alert"]), None)
            .split()
            .unwrap_err();
        assert_eq!(not.read(), Some(&ReadValue::flag(true)));
        assert_eq!(
            not.why(),
            "a popup titled \"Alert\" is still listed after popup-1 was pressed, after looking \
             until the 3 s bound"
        );
        let once = left(&["Alert"], None, None).split().unwrap_err();
        assert_eq!((once.whose(), once.last_reads()), (None, None), "{once:?}");
    }

    #[test]
    fn a_popup_gone_and_listed_again_at_the_last_look_is_still_changing() {
        let stayed = left(&["Alert"], Some(&["Alert"]), Some(1))
            .split()
            .unwrap_err();
        assert_eq!(stayed.read(), Some(&ReadValue::flag(true)));
        assert!(stayed.why().ends_with("it is listed again"), "{stayed:?}");
        let back = left(&["Alert"], Some(&["Other"]), Some(1))
            .split()
            .unwrap_err();
        assert_eq!(
            back.last_reads(),
            Some(&[ReadValue::flag(false), ReadValue::flag(true)])
        );
        assert!(
            back.why().ends_with(
                "read as asked at an earlier look, then gone at one look and listed at the next"
            ),
            "{back:?}"
        );
    }
}
