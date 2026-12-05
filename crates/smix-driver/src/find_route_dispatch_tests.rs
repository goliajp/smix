use super::*;
use smix_selector::{Modifiers, Pattern, Selector};

fn text(t: &str, modifiers: Modifiers) -> Selector {
    Selector::Text {
        text: Pattern::Text(t.into()),
        modifiers,
    }
}

#[test]
fn plain_text_rides_the_find_route() {
    assert!(can_use_find_route(&text("Submit", Modifiers::default())));
}

/// The runner's `/find` decodes `selector.text` and discards
/// everything else, so a conjunction sent there is not merely
/// unsupported — it is silently dropped, and the reply is a
/// confident `found:true` for a match on the text alone.
///
/// `and` shipped in this cycle and the dispatch predicate, which
/// listed the modifiers to exclude, did not mention it. Opting in
/// by saying nothing is what that shape of list does.
#[test]
fn a_conjunction_does_not_ride_the_find_route() {
    let sel = text(
        "Submit",
        Modifiers {
            and: vec![Selector::Id {
                id: "save-button".into(),
                modifiers: Modifiers::default(),
            }],
            ..Modifiers::default()
        },
    );
    assert!(
        !can_use_find_route(&sel),
        "a conjoined selector must resolve host-side; /find would \
         evaluate the text and ignore the conjunction"
    );
}
