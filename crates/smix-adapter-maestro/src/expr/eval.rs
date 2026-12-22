use super::*;

// --------------------------------------------------------------------
// Evaluator
// --------------------------------------------------------------------

/// What an expression, or a part of one, comes to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Read {
    Value(Value),
    /// JavaScript's `undefined`, and the names never set that it comes from.
    Undefined(Vec<String>),
}

impl Read {
    pub(crate) fn is_truthy(&self) -> bool {
        match self {
            Read::Value(v) => v.is_truthy(),
            Read::Undefined(_) => false,
        }
    }
}

/// An evaluated expression.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Evaluated {
    pub(crate) read: Read,
    /// The names never set that an operator read on the way. A name `||` had
    /// a default for is not among them.
    met: Vec<String>,
}

impl Evaluated {
    /// Every name never set that the expression met, once each.
    pub(crate) fn never_set(&self) -> Vec<String> {
        let mut names = self.met.clone();
        if let Read::Undefined(from) = &self.read {
            add(&mut names, from);
        }
        names
    }
}

pub(super) fn evaluate(expr: &Expr, ctx: &Context) -> Result<Evaluated, ExprError> {
    let mut met = Vec::new();
    let read = eval(expr, ctx, &mut met)?;
    Ok(Evaluated { read, met })
}

fn add(names: &mut Vec<String>, more: &[String]) {
    for name in more {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
}

/// A name never set is undefined, as in maestro, whose engine answers so on
/// purpose: `NAME || 'default'` is how a flow gives a default. The names an
/// undefined value comes from go to `met` once an operator other than `||`
/// or `&&`, which hand their operand on, has read it.
fn eval(expr: &Expr, ctx: &Context, met: &mut Vec<String>) -> Result<Read, ExprError> {
    match expr {
        Expr::Literal(v) => Ok(Read::Value(v.clone())),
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
            Ok(match ctx.output.get(key) {
                Some(v) => Read::Value(v.clone()),
                None => Read::Undefined(vec![format!("output.{key}")]),
            })
        }
        Expr::EnvAccess(name) => Ok(match ctx.env.get(name) {
            Some(v) => Read::Value(Value::String(v.clone())),
            // the word for the value itself, not a name that lacks one
            None if name == "undefined" => Read::Undefined(Vec::new()),
            None => Read::Undefined(vec![name.clone()]),
        }),
        Expr::Not(inner) => {
            let v = operand(inner, ctx, met)?;
            Ok(Read::Value(Value::Bool(!v.is_truthy())))
        }
        Expr::Eq(l, r) => {
            let lv = operand(l, ctx, met)?;
            let rv = operand(r, ctx, met)?;
            Ok(Read::Value(Value::Bool(reads_equal(&lv, &rv))))
        }
        Expr::NotEq(l, r) => {
            let lv = operand(l, ctx, met)?;
            let rv = operand(r, ctx, met)?;
            Ok(Read::Value(Value::Bool(!reads_equal(&lv, &rv))))
        }
        Expr::Compare(op, l, r) => {
            let lv = operand(l, ctx, met)?;
            let rv = operand(r, ctx, met)?;
            Ok(Read::Value(Value::Bool(compare(*op, &lv, &rv)?)))
        }
        Expr::And(l, r) => {
            // short-circuit
            let lv = eval(l, ctx, met)?;
            if !lv.is_truthy() {
                return Ok(lv);
            }
            eval(r, ctx, met)
        }
        Expr::Or(l, r) => {
            let lv = eval(l, ctx, met)?;
            if lv.is_truthy() {
                return Ok(lv);
            }
            let rv = eval(r, ctx, met)?;
            Ok(match (lv, rv) {
                (Read::Undefined(mut names), Read::Undefined(more)) => {
                    add(&mut names, &more);
                    Read::Undefined(names)
                }
                (_, rv) => rv,
            })
        }
        Expr::Contains(haystack_expr, needle_expr) => {
            let haystack = defined(eval(haystack_expr, ctx, met)?)?;
            let needle = defined(eval(needle_expr, ctx, met)?)?;
            match (&haystack, &needle) {
                (Value::String(h), Value::String(n)) => {
                    Ok(Read::Value(Value::Bool(h.contains(n.as_str()))))
                }
                _ => Err(ExprError::UnsupportedPattern {
                    snippet: format!("{haystack:?}.contains({needle:?})"),
                    hint: ".contains() only supports string.contains(string)".to_string(),
                }),
            }
        }
    }
}

/// A part an operator reads: the names never set it comes from are met here.
fn operand(expr: &Expr, ctx: &Context, met: &mut Vec<String>) -> Result<Read, ExprError> {
    let read = eval(expr, ctx, met)?;
    if let Read::Undefined(names) = &read {
        add(met, names);
    }
    Ok(read)
}

/// The value where only a value will do.
pub(crate) fn defined(read: Read) -> Result<Value, ExprError> {
    match read {
        Read::Value(v) => Ok(v),
        Read::Undefined(names) if names.is_empty() => Err(ExprError::UndefinedVariable {
            path: "undefined".to_string(),
        }),
        Read::Undefined(names) => Err(ExprError::UndefinedVariable {
            path: names.join(", "),
        }),
    }
}

fn compare(op: Ordering, l: &Read, r: &Read) -> Result<bool, ExprError> {
    let (Read::Value(lv), Read::Value(rv)) = (l, r) else {
        return Ok(false);
    };
    let ord = match (lv, rv) {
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
        return Ok(false);
    };
    Ok(match op {
        Ordering::Lt => ord.is_lt(),
        Ordering::Le => ord.is_le(),
        Ordering::Gt => ord.is_gt(),
        Ordering::Ge => ord.is_ge(),
    })
}

/// Undefined equals itself and null, as `==` has it in JavaScript.
fn reads_equal(a: &Read, b: &Read) -> bool {
    match (a, b) {
        (Read::Value(a), Read::Value(b)) => values_equal(a, b),
        (Read::Undefined(_), Read::Undefined(_)) => true,
        (Read::Undefined(_), Read::Value(v)) | (Read::Value(v), Read::Undefined(_)) => {
            *v == Value::Null
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        _ => false,
    }
}
