//! A key's value, read as the type its reader wants. A value of another
//! type is refused: read as absent, the key would be dropped and the step
//! would run on the default.

use serde_norway::{Mapping, Value};

use super::get_spelled;
use crate::ParseError;

fn typed<'a, T>(
    map: &'a Mapping,
    verb: &str,
    key: &str,
    what: &str,
    read: impl Fn(&'a Value) -> Option<T>,
) -> Result<Option<T>, ParseError> {
    let Some(v) = get_spelled(map, key) else {
        return Ok(None);
    };
    read(v).map(Some).ok_or_else(|| ParseError::InvalidValue {
        field: format!("{verb}.{key}"),
        reason: format!("expected {what}, got {v:?}"),
    })
}

pub(crate) fn opt_bool(map: &Mapping, verb: &str, key: &str) -> Result<Option<bool>, ParseError> {
    typed(map, verb, key, "true or false", Value::as_bool)
}

pub(crate) fn opt_u64(map: &Mapping, verb: &str, key: &str) -> Result<Option<u64>, ParseError> {
    typed(map, verb, key, "a whole number", Value::as_u64)
}

pub(crate) fn opt_str<'a>(
    map: &'a Mapping,
    verb: &str,
    key: &str,
) -> Result<Option<&'a str>, ParseError> {
    typed(map, verb, key, "a string", Value::as_str)
}

/// A string under `key` that has to be there.
pub(crate) fn required_str<'a>(
    map: &'a Mapping,
    verb: &str,
    key: &str,
) -> Result<&'a str, ParseError> {
    opt_str(map, verb, key)?.ok_or_else(|| ParseError::MissingField(format!("{verb}.{key}")))
}
