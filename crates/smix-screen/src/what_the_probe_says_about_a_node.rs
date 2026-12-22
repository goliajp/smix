use super::{Role, collect_visible_summaries, probe_tree_to_a11y};

/// The one node, as the host reads it off the probe's wire.
///
/// `probe_tree_to_a11y` puts the roots under a parent of its own (the
/// screen), so the node asked about is two levels down — the first
/// draft of this helper asserted about the ROOT and reported the
/// root's values as the node's.
fn node_from_wire(node_fields: &str) -> super::A11yNode {
    let json = format!(
        r#"[{{"id":1,"testTag":"root","bounds":[0,0,1080,2340],"focused":false,
                 "enabled":true,"visible":true,"actions":[],
                 "children":[{{{node_fields}}}]}}]"#
    );
    let screen =
        probe_tree_to_a11y(&json).expect("a root carrying a named node converts to a tree");
    screen.children[0].children[0].clone()
}

#[test]
fn a_node_the_probe_says_is_not_showing_is_not_visible() {
    // The probe reports a placed node that is clipped entirely away
    // with an empty rectangle and `visible:false`. Reading that as
    // visible — which a default of `true` does — puts it in the list
    // of things a failure says were on screen.
    let n = node_from_wire(
        r#""id":2,"testTag":"row","bounds":[0,2340,1080,2340],"focused":false,
               "enabled":true,"visible":false,"actions":[],"children":[]"#,
    );
    assert!(!n.visible, "a node reported as hidden reads as visible");
}

#[test]
fn a_masked_compose_field_is_a_secure_field_and_is_written_out_as_bullets() {
    // Compose shows a password field's editable text as bullets and
    // carries what was typed as its input text; a failure listing the
    // elements on screen printed the typed password.
    let n = node_from_wire(
        r#""id":2,"testTag":"pw","bounds":[0,0,100,40],"focused":true,
               "enabled":true,"editableText":"\u2022\u2022\u2022\u2022\u2022\u2022\u2022",
               "inputText":"hunter2","actions":[],"children":[]"#,
    );
    assert_eq!(n.role, Some(Role::SecureTextField));
    assert_eq!(
        n.value.as_deref(),
        Some("hunter2"),
        "matching still reads the value"
    );
    let out = crate::masked(&n);
    assert_eq!(out.value.as_deref(), Some("\u{2022}".repeat(7).as_str()));
    let summary = crate::summarize_node(&n);
    assert!(
        !format!("{summary:?}").contains("hunter2"),
        "a summary carried the value: {summary:?}"
    );
    // a field that is not masked keeps its text everywhere
    let plain = node_from_wire(
        r#""id":3,"testTag":"name","bounds":[0,0,100,40],"focused":false,
               "enabled":true,"editableText":"Ada","inputText":"Ada","actions":[],"children":[]"#,
    );
    assert_eq!(plain.role, Some(Role::TextField));
    assert_eq!(crate::masked(&plain).value.as_deref(), Some("Ada"));
}

#[test]
fn an_older_probe_that_does_not_say_is_taken_as_visible() {
    // Absence is not a "no". A probe from before this field existed
    // says nothing about visibility, and reading its silence as hidden
    // would empty the tree for everyone who has not upgraded.
    let n = node_from_wire(
        r#""id":2,"testTag":"row","bounds":[0,0,100,40],"focused":false,
               "enabled":true,"actions":[],"children":[]"#,
    );
    assert!(n.visible, "a silent probe was read as reporting hidden");
}

#[test]
fn an_empty_fields_hint_is_its_placeholder_and_not_its_text() {
    // The accessibility reader carries a field's hint as
    // `placeholderValue`. A probe tree that dropped it made
    // `text: "type here"` find the fixture's field through one reader
    // and not the other (measured 2026-09-25, emulator-5554).
    let n = node_from_wire(
        r#""id":2,"resourceId":"fixture_input","hint":"type here",
               "className":"android.widget.EditText","bounds":[0,189,1080,313],
               "focused":false,"enabled":true,"actions":[],"children":[]"#,
    );
    assert_eq!(n.placeholder_value.as_deref(), Some("type here"));
    assert_eq!(n.text, None, "the hint was read as the field's content");
}

#[test]
fn a_role_the_wire_spells_is_the_role_a_selector_matches() {
    // The runner fills this from the View's class, with the one table
    // that maps Android classes to roles (`RunnerWire.deriveRole`).
    // `role:button` has to mean the same thing whichever reader
    // answered, and a second copy of that table here is how the two
    // would drift apart.
    let n = node_from_wire(
        r#""id":2,"resourceId":"btn_player_fullscreen","role":"button",
               "className":"android.widget.ImageButton",
               "bounds":[948,934,1039,1025],"focused":false,"enabled":true,
               "visible":true,"actions":[],"children":[]"#,
    );
    assert_eq!(n.role, Some(Role::Button));
    assert_eq!(n.raw_type, "android.widget.ImageButton");
}

#[test]
fn a_spelling_this_build_does_not_know_costs_that_node_its_role_and_nothing_else() {
    // A probe newer than the host can name a role this build has never
    // heard of. Failing the parse would cost the caller the whole
    // screen over one field on one node.
    let n = node_from_wire(
        r#""id":2,"resourceId":"thing","role":"holodeck",
               "bounds":[0,0,10,10],"focused":false,"enabled":true,
               "visible":true,"actions":[],"children":[]"#,
    );
    assert_eq!(n.role, None);
    assert_eq!(n.identifier.as_deref(), Some("thing"));
}

#[test]
fn a_hosted_view_is_addressable_by_its_own_id() {
    let n = node_from_wire(
        r#""id":2,"resourceId":"btn_player_fullscreen",
               "className":"android.widget.ImageButton",
               "bounds":[948,934,1039,1025],"focused":false,"enabled":true,
               "visible":true,"actions":[],"children":[]"#,
    );
    assert_eq!(n.identifier.as_deref(), Some("btn_player_fullscreen"));
}

#[test]
fn what_compose_calls_a_node_wins_over_what_its_class_would_say() {
    // A Compose node carries its own role. Deriving one from a class
    // name as well would let the weaker source overwrite the stronger.
    let n = node_from_wire(
        r#""id":2,"testTag":"tab","role":"tab","className":"android.widget.TextView",
               "bounds":[0,0,100,40],"focused":false,"enabled":true,
               "visible":true,"actions":[],"children":[]"#,
    );
    assert_ne!(n.role, Some(Role::StaticText));
}

#[test]
fn a_node_with_nothing_showing_is_not_listed_among_what_was_on_screen() {
    let json = r#"[{"id":1,"testTag":"root","bounds":[0,0,1080,2340],"focused":false,
             "enabled":true,"visible":true,"actions":[],"children":[
               {"id":2,"testTag":"row","bounds":[0,2340,1080,2340],"focused":false,
                "enabled":true,"visible":false,"actions":[],"children":[]}]}]"#;
    let t = probe_tree_to_a11y(json).expect("a root carrying a named node converts");
    let listed = collect_visible_summaries(&t, 10);
    assert!(
        !listed.iter().any(|s| s.id.as_deref() == Some("row")),
        "a node with an empty rectangle was listed as visible: {listed:?}"
    );
}

/// The role and the value of a node of `fields`.
fn role_and_value(fields: &str) -> (Option<Role>, Option<String>) {
    let n = node_from_wire(&format!(
        r#""id":2,"testTag":"it","bounds":[0,0,100,40],"children":[],{fields}"#
    ));
    (n.role, n.value)
}

#[test]
fn a_node_that_is_no_field_carries_its_state_as_its_value() {
    let says = Some("3 of 5".to_string());
    assert_eq!(
        role_and_value(r#""stateDescription":"3 of 5""#),
        (None, says.clone())
    );
    assert_eq!(
        role_and_value(r#""text":"Wi-Fi","role":"switch","stateDescription":"3 of 5""#),
        (Some(Role::Switch), says)
    );
    assert_eq!(role_and_value(r#""text":"Wi-Fi""#), (None, None));
}

#[test]
fn a_field_s_value_is_what_it_holds_and_never_its_state() {
    let field = Some(Role::TextField);
    let rows = [
        // typed text goes first
        (
            r#""inputText":"Ada","editableText":"Ada","stateDescription":"half""#,
            (field, Some("Ada")),
        ),
        (
            r#""editableText":"Ada","stateDescription":"half""#,
            (field, Some("Ada")),
        ),
        // an empty field is a field
        (
            r#""editableText":"","stateDescription":"Empty""#,
            (field, Some("")),
        ),
        (r#""inputText":"","editableText":"""#, (field, Some(""))),
        // a hosted field holds its text in `text`
        (
            r#""role":"textField","text":"Ada","stateDescription":"half""#,
            (field, None),
        ),
        // a role the app gave a field is kept
        (
            r#""role":"picker","editableText":"Japan","stateDescription":"Collapsed""#,
            (Some(Role::Picker), Some("Japan")),
        ),
    ];
    for (fields, (role, value)) in rows {
        assert_eq!(
            role_and_value(fields),
            (role, value.map(String::from)),
            "{fields}"
        );
    }
}

#[test]
fn a_compose_field_with_a_role_of_its_own_is_still_read_as_a_field() {
    let n = node_from_wire(
        r#""id":2,"role":"picker","editableText":"Japan","bounds":[0,0,100,40],"children":[]"#,
    );
    assert_eq!(crate::field_value(&n), Some("Japan"));
    // the state of a drop-down that holds no text is not typed text
    let n = node_from_wire(
        r#""id":2,"role":"picker","stateDescription":"Collapsed","bounds":[0,0,100,40],"children":[]"#,
    );
    assert_eq!(n.value.as_deref(), Some("Collapsed"));
    assert_eq!(crate::field_value(&n), None);
}
