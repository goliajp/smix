//! A hit on one of several elements a View draws itself.

use smix_runner_wire::{DrawnElement, TapAtCoordResult};

use super::{describe_hit, same_element};
use crate::{ActVerdict, HitElement};

/// `verdict`, unless it is a hit on an element that shares the point with
/// others its View draws: then the View's own code chose which of them the
/// touch was on, and nothing outside it can read the choice.
pub(super) fn told_apart(
    verdict: ActVerdict,
    aimed: &HitElement,
    landed: &TapAtCoordResult,
) -> ActVerdict {
    if verdict != ActVerdict::Confirmed {
        return verdict;
    }
    // both were read from one tree, so a View described in the words of one of
    // its bars is not that bar when only one of them has an identifier
    let shared = landed.several.iter().find_map(|of_one_view| {
        let hit = of_one_view
            .iter()
            .find(|e| aimed.identifier == e.identifier && same_element(aimed, &hit_element(e)))?;
        Some((hit, of_one_view))
    });
    let Some((hit, of_one_view)) = shared else {
        return verdict;
    };
    ActVerdict::Unconfirmable(format!(
        "the touch at the centre of {} was inside {} elements that one View draws itself — {} — \
         and only the app knows which of them it acted on; assert what the tap changed",
        describe(hit),
        of_one_view.len(),
        of_one_view
            .iter()
            .map(describe)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn hit_element(e: &DrawnElement) -> HitElement {
    HitElement {
        identifier: e.identifier.clone(),
        label: e.label.clone(),
        frame: (e.frame.x, e.frame.y, e.frame.w, e.frame.h),
        behind: false,
    }
}

fn describe(e: &DrawnElement) -> String {
    if e.identifier.is_empty() && e.label.is_empty() && !e.text.is_empty() {
        return format!("text={:?}", e.text);
    }
    describe_hit(&hit_element(e))
}
