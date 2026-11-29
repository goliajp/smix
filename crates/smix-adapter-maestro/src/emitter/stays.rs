//! `stays` and `extendedWaitUntil: { shown }` written back as yaml.

use serde_norway::{Mapping, Number, Value};

use super::{EmitError, emit_step, selector_mapping, selector_to_maestro, single};
use crate::{BlockOptions, Condition, Shown, ShownBound, Span};

fn key(k: &str) -> Value {
    Value::String(k.into())
}

fn shown_mapping(shown: &Shown) -> Result<Value, EmitError> {
    let mut m = selector_mapping(&shown.selector)?;
    let (k, f) = match shown.bound {
        ShownBound::AtLeast(f) => ("atLeast", f),
        ShownBound::Below(f) => ("below", f),
    };
    m.insert(key(k), Value::Number(Number::from(f)));
    Ok(Value::Mapping(m))
}

pub(super) fn emit_wait_shown(shown: &Shown, timeout_ms: u64) -> Result<Value, EmitError> {
    let mut inner = Mapping::new();
    inner.insert(key("shown"), shown_mapping(shown)?);
    inner.insert(key("timeout"), Value::Number(Number::from(timeout_ms)));
    Ok(single("extendedWaitUntil", Value::Mapping(inner)))
}

pub(super) fn emit_stays(
    condition: &Condition,
    span: &Span,
    opts: &BlockOptions,
) -> Result<Value, EmitError> {
    let mut inner = Mapping::new();
    let value = match condition {
        Condition::Visible(s) | Condition::NotVisible(s) => selector_to_maestro(s)?,
        Condition::Shown(s) => shown_mapping(s)?,
    };
    inner.insert(key(condition.key()), value);
    match span {
        Span::For(ms) => {
            inner.insert(key("for"), Value::Number(Number::from(*ms)));
        }
        Span::During(steps) => {
            let steps = steps.iter().map(emit_step).collect::<Result<Vec<_>, _>>()?;
            inner.insert(key("during"), Value::Sequence(steps));
        }
    }
    if let Some(label) = &opts.label {
        inner.insert(key("label"), Value::String(label.clone()));
    }
    if opts.optional {
        inner.insert(key("optional"), Value::Bool(true));
    }
    Ok(single("stays", Value::Mapping(inner)))
}
