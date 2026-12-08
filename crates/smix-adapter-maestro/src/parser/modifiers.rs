//! The modifiers a selector map carries beside its base key: where the
//! element stands, which of several it is, and what state it is in.

use serde_norway::Value;
use smix_selector::{Modifiers, Selector};

use super::{opt_bool, opt_u64, selector_under};
use crate::ParseError;

pub(super) fn modifiers_from(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<Modifiers, ParseError> {
    let anchor = |key: &str| -> Result<Option<Box<Selector>>, ParseError> {
        match map.get(Value::String(key.into())) {
            None => Ok(None),
            Some(raw) => Ok(Some(Box::new(selector_under(
                raw,
                &format!("{field}.{key}"),
            )?))),
        }
    };
    // a state written as anything but true or false would otherwise be
    // dropped, and the selector would match whatever state the element is in
    let state = |key: &str| -> Result<Option<bool>, ParseError> {
        match map.get(Value::String(key.into())) {
            None => Ok(None),
            Some(v) => v
                .as_bool()
                .map(Some)
                .ok_or_else(|| ParseError::InvalidValue {
                    field: format!("{field}.{key}"),
                    reason: format!("must be true or false, got {v:?}"),
                }),
        }
    };
    // `nth` is the guide's spelling; `index` is what the parser has
    // always read, and flows were written against the code. A map with
    // both is refused before this is reached.
    let nth = match opt_u64(map, field, "nth")? {
        Some(n) => Some(n),
        None => opt_u64(map, field, "index")?,
    };
    Ok(Modifiers {
        near: anchor("near")?,
        below: anchor("below")?,
        above: anchor("above")?,
        left_of: anchor("leftOf")?,
        right_of: anchor("rightOf")?,
        inside: anchor("inside")?,
        ancestor: anchor("ancestor")?,
        nth: nth.map(|n| n as usize),
        first: opt_bool(map, field, "first")?,
        last: opt_bool(map, field, "last")?,
        and: Vec::new(),
        enabled: state("enabled")?,
        selected: state("selected")?,
        checked: state("checked")?,
    })
}
