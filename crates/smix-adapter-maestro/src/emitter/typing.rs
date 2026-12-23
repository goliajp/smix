use super::*;

pub(super) fn emit_typing_step(step: &Step) -> Result<Value, EmitError> {
    match step {
        Step::InputText(s) => Ok(single("inputText", Value::String(s.clone()))),
        Step::InputTextInto(args) => emit_typing(step, Some(&args.selector), &args.text),
        Step::SetText(args) if args.reads.is_some() => {
            emit_typing(step, args.selector.as_ref(), &args.text)
        }
        Step::InputSecret(args) if args.reads_secret.is_some() => {
            emit_typing(step, args.selector.as_ref(), &args.env)
        }
        Step::PasteText(args) if let (Some(text), Some(reads)) = (&args.text, &args.reads) => {
            Ok(single(
                "pasteText",
                Value::Mapping(typing_values("text", text, "reads", Some(reads))),
            ))
        }
        Step::SetText(..) | Step::InputSecret(..) | Step::PasteText(..) => {
            Err(EmitError::Unsupported {
                verb: step_verb(step),
            })
        }
        _ => unreachable!("emit_typing_step routed a step it does not take"),
    }
}

fn emit_typing(step: &Step, selector: Option<&Selector>, value: &str) -> Result<Value, EmitError> {
    let (value_key, reads_key, reads, set) = match step {
        Step::InputTextInto(args) => ("text", "reads", args.reads.as_deref(), false),
        Step::SetText(args) => ("text", "reads", args.reads.as_deref(), true),
        Step::InputSecret(args) => (
            "secret",
            "readsSecret",
            args.reads_secret.as_deref(),
            args.set,
        ),
        _ => unreachable!("emit_typing takes only inputText mappings"),
    };
    let mut inner = Mapping::new();
    match selector {
        Some(Selector::Id { id, modifiers }) if is_default_modifiers(modifiers) => {
            inner.insert(Value::String("id".into()), Value::String(id.clone()));
        }
        None => {}
        Some(Selector::Focused { .. })
            if matches!(step, Step::InputTextInto(_)) && reads.is_some() => {}
        Some(_) => return Err(EmitError::Unsupported { verb: "inputText" }),
    }
    inner.extend(typing_values(value_key, value, reads_key, reads));
    if set {
        inner.insert(
            Value::String("method".into()),
            Value::String("setText".into()),
        );
    }
    Ok(single("inputText", Value::Mapping(inner)))
}

fn typing_values(value_key: &str, value: &str, reads_key: &str, reads: Option<&str>) -> Mapping {
    let mut inner = Mapping::new();
    inner.insert(Value::String(value_key.into()), Value::String(value.into()));
    if let Some(reads) = reads {
        inner.insert(Value::String(reads_key.into()), Value::String(reads.into()));
    }
    inner
}
