//! A hit on one of several elements a View draws itself.

use smix_runner_wire::TapAtCoordResult;

use super::{describe_hit, hit_element, same_element};
use crate::{ActVerdict, HitElement};

/// `verdict`, unless it is a hit on an element that shares the point with
/// others its View draws: then the View's own code chose which of them the
/// touch was on, and nothing outside it can read the choice.
pub(super) fn told_apart(
    verdict: ActVerdict,
    aimed: &HitElement,
    landed: &TapAtCoordResult,
) -> ActVerdict {
    let several: Vec<HitElement> = landed.several.iter().map(hit_element).collect();
    if verdict != ActVerdict::Confirmed || !several.iter().any(|e| same_element(aimed, e)) {
        return verdict;
    }
    ActVerdict::Unconfirmable(format!(
        "the touch at the centre of {} was inside {} elements that one View draws itself — {} — \
         and only the app knows which of them it acted on; assert what the tap changed",
        describe_hit(aimed),
        several.len(),
        several
            .iter()
            .map(describe_hit)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}
