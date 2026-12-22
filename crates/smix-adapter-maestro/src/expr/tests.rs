use super::*;

fn value(src: &str, ctx: &Context) -> Result<Value, ExprError> {
    parse_and_eval(src, ctx).and_then(|e| defined(e.read))
}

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
    let v = value("true", &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(true));
    assert!(v.is_truthy());
}

#[test]
fn literal_string_eq() {
    let v = value(r#""hello" == "hello""#, &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn output_var_read() {
    let ctx = ctx_with(&[("foo", Value::String("bar".to_string()))]);
    let v = value("output.foo == \"bar\"", &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn output_bracket_access() {
    let ctx = ctx_with(&[("k1", Value::Number(42.0))]);
    let v = value("output[\"k1\"] == 42", &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
}

#[test]
fn and_or_logic() {
    let ctx = ctx_with(&[("a", Value::Bool(true)), ("b", Value::Bool(false))]);
    assert_eq!(
        value("output.a && !output.b", &ctx).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        value("output.a || output.b", &ctx).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        value("!output.a && output.b", &ctx).unwrap(),
        Value::Bool(false)
    );
}

#[test]
fn string_contains() {
    let ctx = ctx_with(&[("title", Value::String("Counting Areas".to_string()))]);
    let v = value(r#"output.title.contains("Counting")"#, &ctx).unwrap();
    assert_eq!(v, Value::Bool(true));
    let v2 = value(r#"output.title.contains("Crowd")"#, &ctx).unwrap();
    assert_eq!(v2, Value::Bool(false));
}

fn read(src: &str) -> Evaluated {
    parse_and_eval(src, &Context::default()).unwrap_or_else(|e| panic!("{src}: {e}"))
}

/// Maestro's own cases first: "undeclared variables are falsy" and the
/// default for an undeclared one.
#[test]
fn a_name_never_set_is_undefined() {
    let mut walked = 0;
    for (src, value, never_set) in [
        ("!!foo", Some(Value::Bool(false)), vec!["foo"]),
        (
            "MY_ENV_VAR || 'default-value'",
            Some(Value::String("default-value".into())),
            vec![],
        ),
        ("output.missing", None, vec!["output.missing"]),
        ("foo", None, vec!["foo"]),
        ("!foo", Some(Value::Bool(true)), vec!["foo"]),
        ("foo == 'a'", Some(Value::Bool(false)), vec!["foo"]),
        ("foo != 'a'", Some(Value::Bool(true)), vec!["foo"]),
        ("foo == ''", Some(Value::Bool(false)), vec!["foo"]),
        ("foo == 0", Some(Value::Bool(false)), vec!["foo"]),
        ("foo == false", Some(Value::Bool(false)), vec!["foo"]),
        ("foo == null", Some(Value::Bool(true)), vec!["foo"]),
        ("null != foo", Some(Value::Bool(false)), vec!["foo"]),
        ("foo == bar", Some(Value::Bool(true)), vec!["foo", "bar"]),
        ("foo == undefined", Some(Value::Bool(true)), vec!["foo"]),
        ("foo < 1", Some(Value::Bool(false)), vec!["foo"]),
        ("1 <= foo", Some(Value::Bool(false)), vec!["foo"]),
        ("foo > 'a'", Some(Value::Bool(false)), vec!["foo"]),
        ("foo >= foo", Some(Value::Bool(false)), vec!["foo"]),
        ("foo && true", None, vec!["foo"]),
        ("true && foo", None, vec!["foo"]),
        ("foo || bar", None, vec!["foo", "bar"]),
        ("(foo && bar) || 1", Some(Value::Number(1.0)), vec![]),
        ("(foo || bar) || 1", Some(Value::Number(1.0)), vec![]),
        ("foo || null", Some(Value::Null), vec![]),
        ("foo == 1 || 2", Some(Value::Number(2.0)), vec!["foo"]),
        ("true || foo", Some(Value::Bool(true)), vec![]),
        ("false && foo", Some(Value::Bool(false)), vec![]),
    ] {
        let read = read(src);
        assert_eq!(read.never_set(), never_set, "{src}");
        let came_to = match read.read {
            Read::Value(v) => Some(v),
            Read::Undefined(_) => None,
        };
        assert_eq!(came_to, value, "{src}");
        walked += 1;
    }
    assert_eq!(walked, 27);
}

#[test]
fn contains_on_a_name_never_set_is_an_error_that_names_it() {
    for src in [
        "output.missing.contains('a')",
        "'a'.contains(output.missing)",
        "(output.missing || output.missing).contains('a')",
    ] {
        let err = parse_and_eval(src, &Context::default()).unwrap_err();
        assert_eq!(
            err,
            ExprError::UndefinedVariable {
                path: "output.missing".into()
            },
            "{src}"
        );
    }
}

#[test]
fn arithmetic_unsupported() {
    let err = value("1 + 2", &Context::default()).unwrap_err();
    assert!(matches!(err, ExprError::UnsupportedPattern { .. }));
}

#[test]
fn ternary_unsupported() {
    let err = value("true ? 1 : 2", &Context::default()).unwrap_err();
    assert!(matches!(err, ExprError::UnsupportedPattern { .. }));
}

#[test]
fn paren_precedence() {
    let v = value("(true || false) && false", &Context::default()).unwrap();
    assert_eq!(v, Value::Bool(false));
}

#[test]
fn not_equal_is_the_negation_of_equal() {
    let ctx = Context::default();
    assert_eq!(value("1 != 2", &ctx).unwrap(), Value::Bool(true));
    assert_eq!(value("1 != 1", &ctx).unwrap(), Value::Bool(false));
    assert_eq!(value(r#""a" != "a""#, &ctx).unwrap(), Value::Bool(false));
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
