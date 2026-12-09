//! What a selector that matched nothing asked for, for the hints its
//! failure gives.

use smix_selector::{Pattern, Selector};
use smix_selector_resolver::failure::{Asked, Written};

/// The words `selector` asked for and how they are matched; `None` for a
/// selector that names none.
pub(crate) fn asked(selector: &Selector) -> Option<Asked> {
    let said = crate::base_text_or_id(selector)?;
    Some(Asked {
        said,
        written: written(selector),
    })
}

fn written(selector: &Selector) -> Written {
    match selector {
        Selector::Text {
            text: Pattern::Text(_),
            ..
        }
        | Selector::Role {
            name: Some(Pattern::Text(_)),
            ..
        }
        | Selector::LocalizedText { .. } => Written::Text,
        Selector::Label { .. } => Written::Label,
        Selector::AnchorRelative { anchor, .. } => written(anchor),
        Selector::Fallback { fallback } => fallback.first().map_or(Written::Otherwise, written),
        Selector::Text {
            text: Pattern::Regex { .. },
            ..
        }
        | Selector::Role { .. }
        | Selector::Id { .. }
        | Selector::OcrText { .. }
        | Selector::Focused { .. }
        | Selector::Anchor { .. }
        | Selector::Point { .. } => Written::Otherwise,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(yaml: &str) -> Option<Asked> {
        let selector: Selector = serde_json::from_str(yaml).expect("a selector");
        asked(&selector)
    }

    #[test]
    fn a_literal_a_label_and_a_regular_expression_are_told_apart() {
        let cases = [
            (r#"{"text": "Total\\n12"}"#, Written::Text),
            (r#"{"label": "Total\\n12"}"#, Written::Label),
            (r#"{"text": {"regex": "Total\\n12"}}"#, Written::Otherwise),
            (r#"{"id": "Total\\n12"}"#, Written::Otherwise),
            (
                r#"{"fallback": [{"label": "Total\\n12"}, {"id": "t"}]}"#,
                Written::Label,
            ),
        ];
        let mut walked = 0;
        for (selector, written) in cases {
            let asked = of(selector).expect("it names words");
            assert_eq!(asked.said, "Total\\n12", "{selector}");
            assert_eq!(asked.written, written, "{selector}");
            walked += 1;
        }
        assert_eq!(walked, 5);
        assert_eq!(of(r#"{"focused": true}"#), None);
    }
}
