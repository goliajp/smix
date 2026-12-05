
use super::*;

#[test]
fn default_is_empty() {
    assert!(Modifiers::default().is_empty());
}

/// The three call sites this replaced each missed at least `and`,
/// and reported a conjoined selector as carrying no modifiers —
/// which made two emitters write it out without its conjunction and
/// the driver send it to a route that cannot evaluate one.
#[test]
fn a_conjunction_is_not_empty() {
    let m = Modifiers {
        and: vec![Selector::Id {
            id: "save".into(),
            modifiers: Modifiers::default(),
        }],
        ..Modifiers::default()
    };
    assert!(!m.is_empty());
}

/// The two recorder emitters also predated these two.
#[test]
fn inside_and_ancestor_are_not_empty() {
    let sel = || {
        Box::new(Selector::Text {
            text: Pattern::Text("Row".into()),
            modifiers: Modifiers::default(),
        })
    };
    assert!(
        !Modifiers {
            inside: Some(sel()),
            ..Modifiers::default()
        }
        .is_empty()
    );
    assert!(
        !Modifiers {
            ancestor: Some(sel()),
            ..Modifiers::default()
        }
        .is_empty()
    );
}
