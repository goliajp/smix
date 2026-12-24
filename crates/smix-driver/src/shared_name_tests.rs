use super::*;
use serde_json::{Value, json};

/// An element named `identifier` and `label`, both empty for none.
pub(crate) fn el(role: &str, identifier: &str, label: &str, children: Vec<Value>) -> Value {
    json!({
        "rawType": role, "elementTypeRaw": 1, "role": role, "identifier": identifier,
        "label": label, "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "bounds": {"x": 200.0, "y": 400.0, "w": 100.0, "h": 40.0}, "children": children
    })
}

pub(crate) fn field(identifier: &str, label: &str) -> Value {
    el("textField", identifier, label, vec![])
}

/// Who goes by the name of the first child on a screen of `children`.
fn count_of_first(children: Vec<Value>) -> Count {
    let mut tree: A11yNode = serde_json::from_value(el("cell", "", "", children)).unwrap();
    tree.bounds.w = 400.0;
    let first = &tree.children[0];
    let name = Tapped::of(
        first.identifier.as_deref().unwrap_or_default(),
        first.label.as_deref().unwrap_or_default(),
        words_of(first.text.as_deref(), first.role, None, None),
    );
    Count::of(&tree, first, name.as_ref())
}

/// Screens, and whether the name of the first element on each is shared.
pub(crate) fn screens_by_shared_name() -> Vec<(&'static str, Vec<Value>, bool)> {
    let worded = || {
        let mut heading = el("staticText", "", "", vec![]);
        heading["text"] = "Email".into();
        heading
    };
    vec![
        ("one field", vec![field("a", "A")], false),
        ("two fields", vec![field("a", "A"), field("a", "B")], true),
        (
            "one label on two fields",
            vec![field("", "A"), field("", "A")],
            true,
        ),
        (
            "a field with an identifier of its own is not compared by label",
            vec![field("", "A"), field("b", "A")],
            false,
        ),
        (
            "one label, two identifiers",
            vec![field("a", "A"), field("b", "A")],
            false,
        ),
        (
            "a name on what holds two fields",
            vec![el("cell", "a", "", vec![field("", ""), field("", "")])],
            true,
        ),
        (
            "a name on what holds one field",
            vec![el("cell", "a", "", vec![field("", "")])],
            false,
        ),
        (
            "what holds a field, and that field, with one name",
            vec![el("cell", "a", "", vec![field("a", "")])],
            false,
        ),
        (
            "a search field holding its one input",
            vec![el("searchField", "a", "", vec![field("a", "")])],
            false,
        ),
        (
            "an editable element over two inputs",
            vec![el("textField", "a", "", vec![field("", ""), field("", "")])],
            true,
        ),
        (
            "a frame, the input beside it and a caption with its name",
            vec![
                el("cell", "", "A", vec![]),
                field("", ""),
                el("staticText", "", "A", vec![]),
            ],
            true,
        ),
        (
            "a field and a caption with its name",
            vec![field("", "A"), el("staticText", "", "A", vec![])],
            false,
        ),
        (
            "a frame beside its input, with the identifier of another row's input",
            vec![el("cell", "a", "", vec![]), field("", ""), field("a", "")],
            true,
        ),
        (
            "a frame beside its input, its name its own",
            vec![el("cell", "a", "", vec![]), field("", "")],
            false,
        ),
        ("words on two headings", vec![worded(), worded()], true),
        ("no name", vec![field("", ""), field("", "")], false),
    ]
}

#[test]
fn a_name_is_shared_by_two_fields_or_by_two_elements_when_the_tapped_one_holds_no_field() {
    for (what, children, shared) in screens_by_shared_name() {
        assert_eq!(count_of_first(children).name_is_shared(), shared, "{what}");
    }
}

/// Screens, and what the name of the first element on each says of a field.
pub(crate) fn screens_by_withheld_name() -> Vec<(&'static str, Vec<Value>, Option<NameWithheld>)> {
    let frame = || el("cell", "a", "", vec![]);
    let caption = || el("staticText", "a", "", vec![]);
    vec![
        (
            "a frame and another row's input",
            vec![frame(), field("", ""), field("a", "")],
            Some(NameWithheld::FieldHasIt),
        ),
        (
            "a frame and a caption",
            vec![frame(), field("", ""), caption()],
            Some(NameWithheld::NoFieldHasIt),
        ),
        (
            "a frame and a wrapper of another row's input",
            vec![
                frame(),
                field("", ""),
                el("cell", "a", "", vec![field("", "")]),
            ],
            Some(NameWithheld::NoFieldHasIt),
        ),
        (
            "a frame and a search field holding another row's input",
            vec![
                frame(),
                field("", ""),
                el("searchField", "a", "", vec![field("", "")]),
            ],
            Some(NameWithheld::FieldHasIt),
        ),
        ("a lone frame", vec![frame(), field("", "")], None),
        (
            "a field and a caption",
            vec![field("a", ""), caption()],
            None,
        ),
        (
            "a wrapper and its field, and a caption",
            vec![el("cell", "a", "", vec![field("a", "")]), caption()],
            None,
        ),
        (
            "a frame and two fields of the name",
            vec![frame(), field("a", ""), field("a", "")],
            None,
        ),
        (
            "no name",
            vec![el("cell", "", "", vec![]), field("", "")],
            None,
        ),
    ]
}

#[test]
fn a_frame_whose_name_another_element_carries_names_no_field() {
    for (what, children, withheld) in screens_by_withheld_name() {
        assert_eq!(
            count_of_first(children).names_no_field(),
            withheld,
            "{what}"
        );
    }
}

#[test]
fn the_centre_sent_for_a_wrapper_is_of_its_one_innermost_field() {
    let centre = |wrapper: Value| {
        let mut tree: A11yNode = serde_json::from_value(el("cell", "", "", vec![wrapper])).unwrap();
        (tree.bounds.w, tree.bounds.h) = (400.0, 800.0);
        sole_field_centre(&tree, &tree.children[0])
    };
    let shown = Some([250.0 / 400.0, 420.0 / 800.0]);
    assert_eq!(centre(el("cell", "a", "", vec![field("", "")])), shown);
    let search = el("searchField", "", "", vec![field("", "")]);
    assert_eq!(centre(el("cell", "a", "", vec![search])), shown);
    // what its scrolling container shows of it
    let mut cut = field("", "");
    cut["visibleBounds"] = json!({"x": 200.0, "y": 400.0, "w": 60.0, "h": 40.0});
    assert_eq!(
        centre(el("cell", "a", "", vec![cut])),
        Some([230.0 / 400.0, 420.0 / 800.0])
    );
    let mut off = field("", "");
    off["bounds"]["y"] = json!(900.0);
    for none in [
        field("a", ""),
        el("cell", "a", "", vec![]),
        el("cell", "a", "", vec![field("", ""), field("", "")]),
        el("cell", "a", "", vec![off]),
    ] {
        assert_eq!(centre(none), None);
    }
}

#[test]
fn a_state_does_not_take_a_row_s_words_from_being_its_name() {
    let mut row = el("other", "", "", vec![]);
    row["role"] = Value::Null;
    row["text"] = "Wi-Fi".into();
    row["value"] = "On".into();
    let row: A11yNode = serde_json::from_value(row).unwrap();
    let name = Tapped::of("", "", Some("Wi-Fi")).unwrap();
    assert!(carries(&row, &name), "the state hid the row's words");
    let mut typed = field("", "");
    typed["text"] = "Wi-Fi".into();
    typed["value"] = "Wi-Fi".into();
    let typed: A11yNode = serde_json::from_value(typed).unwrap();
    assert!(!carries(&typed, &name), "typed text was taken for a name");
}
