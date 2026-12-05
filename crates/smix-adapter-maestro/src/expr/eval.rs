use super::*;

// --------------------------------------------------------------------
// Evaluator
// --------------------------------------------------------------------

pub(super) fn eval(expr: &Expr, ctx: &Context) -> Result<Value, ExprError> {
    match expr {
        Expr::Literal(v) => Ok(v.clone()),
        Expr::OutputAccess(path) => {
            // The output store is a flat map<String, Value>; a single
            // key indexes `ctx.output`. `path.len() > 1` no longer
            // arises from the parser (single-key lookup), but keep the
            // explicit-unsupported guard for internal consistency.
            if path.len() != 1 {
                return Err(ExprError::UnsupportedPattern {
                    snippet: format!("output.{}", path.join(".")),
                    hint: "nested output access (output.x.y) is not supported; flatten the key"
                        .to_string(),
                });
            }
            let key = &path[0];
            ctx.output
                .get(key)
                .cloned()
                .ok_or_else(|| ExprError::UndefinedVariable {
                    path: format!("output.{key}"),
                })
        }
        Expr::EnvAccess(name) => {
            // Bare `${NAME}` → env lookup. Missing key is an error
            // (matches Maestro `-e KEY=VAL` semantics where unset is
            // an author bug, not a silent empty string).
            ctx.env
                .get(name)
                .cloned()
                .map(Value::String)
                .ok_or_else(|| ExprError::UndefinedVariable { path: name.clone() })
        }
        Expr::Not(inner) => {
            let v = eval(inner, ctx)?;
            Ok(Value::Bool(!v.is_truthy()))
        }
        Expr::Eq(l, r) => {
            let lv = eval(l, ctx)?;
            let rv = eval(r, ctx)?;
            Ok(Value::Bool(values_equal(&lv, &rv)))
        }
        Expr::NotEq(l, r) => {
            let lv = eval(l, ctx)?;
            let rv = eval(r, ctx)?;
            Ok(Value::Bool(!values_equal(&lv, &rv)))
        }
        Expr::Compare(op, l, r) => {
            let lv = eval(l, ctx)?;
            let rv = eval(r, ctx)?;
            let ord = match (&lv, &rv) {
                (Value::Number(a), Value::Number(b)) => a.partial_cmp(b),
                (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
                // No implicit conversion. JS would compare "10" < 9 by
                // coercing, and an assertion that quietly answers on a
                // reading the author did not intend is worse than one
                // that refuses — the same call this file already makes
                // for unsupported constructs.
                _ => {
                    return Err(ExprError::UnsupportedPattern {
                        snippet: format!("{lv:?} {op:?} {rv:?}"),
                        hint: "relational comparison needs two numbers or two strings; \
                               no implicit conversion is performed"
                            .to_string(),
                    });
                }
            };
            // NaN compares to nothing, so `partial_cmp` is None and
            // every relational operator is false — the IEEE answer.
            let Some(ord) = ord else {
                return Ok(Value::Bool(false));
            };
            Ok(Value::Bool(match op {
                Ordering::Lt => ord.is_lt(),
                Ordering::Le => ord.is_le(),
                Ordering::Gt => ord.is_gt(),
                Ordering::Ge => ord.is_ge(),
            }))
        }
        Expr::And(l, r) => {
            // short-circuit
            let lv = eval(l, ctx)?;
            if !lv.is_truthy() {
                return Ok(lv);
            }
            eval(r, ctx)
        }
        Expr::Or(l, r) => {
            let lv = eval(l, ctx)?;
            if lv.is_truthy() {
                return Ok(lv);
            }
            eval(r, ctx)
        }
        Expr::Contains(haystack_expr, needle_expr) => {
            let haystack = eval(haystack_expr, ctx)?;
            let needle = eval(needle_expr, ctx)?;
            match (&haystack, &needle) {
                (Value::String(h), Value::String(n)) => Ok(Value::Bool(h.contains(n.as_str()))),
                _ => Err(ExprError::UnsupportedPattern {
                    snippet: format!("{haystack:?}.contains({needle:?})"),
                    hint: ".contains() only supports string.contains(string)".to_string(),
                }),
            }
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        // mixed types compare via stringification (loose-equal lite)
        _ => false,
    }
}
