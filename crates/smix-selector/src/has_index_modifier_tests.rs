
use super::*;

#[test]
fn plain_text_has_no_index() {
    assert!(
        !Selector::Text {
            text: Pattern::Text("Save".into()),
            modifiers: Modifiers::default(),
        }
        .has_index_modifier()
    );
}

#[test]
fn nth_on_text_is_an_index() {
    assert!(
        Selector::Text {
            text: Pattern::Text("Save".into()),
            modifiers: Modifiers {
                nth: Some(1),
                ..Modifiers::default()
            },
        }
        .has_index_modifier()
    );
}

/// The variant both hand-written copies stopped short of. The
/// resolver reads `OcrText`'s index modifiers, so before this the
/// same selector picked one match through a flow and returned every
/// match through the node and FFI surfaces.
#[test]
fn nth_on_ocr_text_is_an_index() {
    assert!(
        Selector::OcrText {
            ocr_text: "Save".into(),
            locales: Vec::new(),
            modifiers: Modifiers {
                nth: Some(1),
                ..Modifiers::default()
            },
        }
        .has_index_modifier()
    );
}
