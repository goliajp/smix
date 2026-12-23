//! The selector a failure carries, with what may not be said masked in the
//! words it holds, as the message that describes it is masked.

use smix_selector::{AnchorBox, Modifiers, Pattern, Selector};

type Mask<'a> = &'a dyn Fn(&str) -> String;

/// `mask` on every word `selector` takes from its caller. A role, a locale
/// and the numbers are no such words.
pub(super) fn mask_selector(selector: &mut Selector, mask: Mask<'_>) {
    match selector {
        Selector::Text { text, modifiers } => {
            mask_pattern(text, mask);
            mask_modifiers(modifiers, mask);
        }
        Selector::Id {
            id: said,
            modifiers,
        }
        | Selector::Label {
            label: said,
            modifiers,
        }
        | Selector::OcrText {
            ocr_text: said,
            locales: _,
            modifiers,
        } => {
            *said = mask(said);
            mask_modifiers(modifiers, mask);
        }
        Selector::Role {
            role: _,
            name,
            modifiers,
        } => {
            if let Some(name) = name {
                mask_pattern(name, mask);
            }
            mask_modifiers(modifiers, mask);
        }
        Selector::LocalizedText {
            localized_text,
            modifiers,
        } => {
            for said in localized_text.values_mut() {
                *said = mask(said);
            }
            mask_modifiers(modifiers, mask);
        }
        Selector::Anchor { anchor, index: _ } => mask_anchor(anchor, mask),
        Selector::AnchorRelative {
            anchor,
            dx: _,
            dy: _,
        } => mask_selector(anchor, mask),
        Selector::Fallback { fallback } => {
            for layer in fallback {
                mask_selector(layer, mask);
            }
        }
        Selector::Focused { focused: _ } | Selector::Point { nx: _, ny: _ } => {}
    }
}

fn mask_pattern(pattern: &mut Pattern, mask: Mask<'_>) {
    match pattern {
        Pattern::Text(said)
        | Pattern::Regex {
            regex: said,
            flags: _,
        } => *said = mask(said),
    }
}

fn mask_modifiers(modifiers: &mut Modifiers, mask: Mask<'_>) {
    let Modifiers {
        near,
        below,
        above,
        left_of,
        right_of,
        inside,
        ancestor,
        and,
        nth: _,
        first: _,
        last: _,
        enabled: _,
        selected: _,
        checked: _,
    } = modifiers;
    for other in [near, below, above, left_of, right_of, inside, ancestor]
        .into_iter()
        .flatten()
    {
        mask_selector(other, mask);
    }
    for other in and {
        mask_selector(other, mask);
    }
}

fn mask_anchor(anchor: &mut AnchorBox, mask: Mask<'_>) {
    let AnchorBox {
        near,
        below,
        above,
        left_of,
        right_of,
        inside,
        ancestor,
    } = anchor;
    for other in [near, below, above, left_of, right_of, inside, ancestor]
        .into_iter()
        .flatten()
    {
        mask_selector(other, mask);
    }
}
