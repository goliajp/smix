use super::*;

pub(super) fn ctx_with(entries: &[(&str, Value)]) -> Context {
    let mut output = BTreeMap::new();
    for (k, v) in entries {
        output.insert((*k).to_string(), v.clone());
    }
    Context {
        output,
        env: BTreeMap::new(),
    }
}

#[test]
fn literal_true_is_truthy() {
    let v = parse_and_eval("true", &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(true));
    assert!(v.is_truthy());
}

#[test]
fn literal_string_eq() {
    let v = parse_and_eval(r#""hello" == "hello""#, &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn output_var_read() {
    let ctx = ctx_with(&[("foo", Value::String("bar".to_string()))]);
    let v = parse_and_eval("output.foo == \"bar\"", &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn output_bracket_access() {
    let ctx = ctx_with(&[("k1", Value::Number(42.0))]);
    let v = parse_and_eval("output[\"k1\"] == 42", &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn and_or_logic() {
    let ctx = ctx_with(&[("a", Value::Bool(true)), ("b", Value::Bool(false))]);
    assert_eq!(
        parse_and_eval("output.a && !output.b", &ctx).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        parse_and_eval("output.a || output.b", &ctx).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        parse_and_eval("!output.a && output.b", &ctx).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn string_contains() {
    let ctx = ctx_with(&[("title", Value::String("Counting Areas".to_string()))]);
    let v = parse_and_eval(r#"output.title.contains("Counting")"#, &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
    let v2 = parse_and_eval(r#"output.title.contains("Crowd")"#, &ctx).unwrap();
    assert_eq!(v2, Value::Bool(false));
}

#[test]
fn undefined_variable_errors() {
    let err = parse_and_eval("output.missing", &Context::default()).unwrap_err();
    assert!(matches!(err, ExprError::UndefinedVariable { path } if path == "output.missing"));
}

#[test]
fn arithmetic_unsupported() {
    let err = parse_and_eval("1 + 2", &Context::default()).unwrap_err();
    assert!(matches!(err, ExprError::UnsupportedPattern { .. }));
}

#[test]
fn ternary_unsupported() {
    let err = parse_and_eval("true ? 1 : 2", &Context::default()).unwrap_err();
    assert!(matches!(err, ExprError::UnsupportedPattern { .. }));
}

#[test]
fn paren_precedence() {
    let v = parse_and_eval("(true || false) && false", &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(false));
}

#[test]
fn not_equal_is_the_negation_of_equal() {
    let ctx = Context::default();
    assert_eq!(parse_and_eval("1 != 2", &ctx).unwrap(), Value::Bool(true));
    assert_eq!(parse_and_eval("1 != 1", &ctx).unwrap(), Value::Bool(false));
    assert_eq!(
        parse_and_eval(r#""a" != "a""#, &ctx).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn a_context_printed_for_debugging_names_its_variables_and_not_their_values() {
    let mut ctx = ctx_with(&[
        ("token", Value::String("hunter2-token".to_string())),
        ("count", Value::Number(4.0)),
        ("blank", Value::String(String::new())),
    ]);
    ctx.env.insert("E2E_PW".into(), "hunter2-secret".into());
    let said = format!("{ctx:?}");
    assert!(!said.contains("hunter2"), "{said}");
    for other in ["token", "Number(4.0)", "E2E_PW", "String(\"\")"] {
        assert!(said.contains(other), "{other} is missing: {said}");
    }
}
