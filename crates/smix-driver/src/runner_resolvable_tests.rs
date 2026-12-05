use super::*;
use smix_selector::{Modifiers, Pattern, Selector};

/// The three forms a runner-side route can match directly.
///
/// The guard used to accept only plain text, which is why
/// `dispatch: daemonProxy` could never address an RN testID — the
/// one thing that escape hatch exists for. The actions guide has
/// documented that pairing since it was written.
#[test]
fn runner_resolvable_accepts_plain_text() {
    let sel = Selector::Text {
        text: Pattern::Text("Sign In".into()),
        modifiers: Modifiers::default(),
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_ok());
}

#[test]
fn runner_resolvable_accepts_id() {
    let sel = Selector::Id {
        id: "btn-login".into(),
        modifiers: Modifiers::default(),
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_ok());
}

#[test]
fn runner_resolvable_accepts_label() {
    let sel = Selector::Label {
        label: "Sign In".into(),
        modifiers: Modifiers::default(),
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_ok());
}

/// Regex needs the host's pattern semantics. Accepting it here
/// would mean a second implementation inside XCUITest.
#[test]
fn runner_resolvable_rejects_regex_text() {
    let sel = Selector::Text {
        text: Pattern::Regex {
            regex: "^Sign".into(),
            flags: "i".into(),
        },
        modifiers: Modifiers::default(),
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_err());
}

/// Roles need the rawType→Role table, which lives host-side.
#[test]
fn runner_resolvable_rejects_role() {
    let sel = Selector::Role {
        role: smix_selector::Role::Button,
        name: None,
        modifiers: Modifiers::default(),
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_err());
}

/// Modifiers need the whole tree walk; an accepted form with a
/// modifier attached would silently drop the modifier.
#[test]
fn runner_resolvable_rejects_index_modifier() {
    let sel = Selector::Id {
        id: "row".into(),
        modifiers: Modifiers {
            nth: Some(2),
            ..Modifiers::default()
        },
    };
    assert!(require_runner_resolvable_selector(&sel, "/tap").is_err());
}
