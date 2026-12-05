use super::*;
use smix_selector::{Modifiers, Pattern};

#[test]
fn text_in_no_tree_points_at_what_keeps_it_from_accessibility_and_at_pixels() {
    let sel = Selector::Text {
        text: Pattern::Text("Screenshot saved".into()),
        modifiers: Modifiers::default(),
    };
    let hint =
        wait_miss_hint(&sel, false).expect("a text that was never found says why it may not be");
    assert!(hint.contains("alpha 0"), "{hint}");
    assert!(hint.contains("accessibilityElements"), "{hint}");
    assert!(hint.contains("ocrText"), "{hint}");
}

#[test]
fn an_id_that_was_never_found_is_not_told_about_text() {
    let sel = Selector::Id {
        id: "toast".into(),
        modifiers: Modifiers::default(),
    };
    assert!(wait_miss_hint(&sel, false).is_none());
}

#[test]
fn a_match_the_live_check_refuted_keeps_its_own_hint() {
    let sel = Selector::Id {
        id: "row".into(),
        modifiers: Modifiers::default(),
    };
    assert!(
        wait_miss_hint(&sel, true)
            .expect("hint")
            .contains("scrollUntilVisible")
    );
}
