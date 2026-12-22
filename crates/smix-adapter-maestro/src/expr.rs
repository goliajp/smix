//! Minimal yaml expression engine (adapter-internal).
//!
//! Implements a JS-like literal closure evaluator for Maestro-style
//! `${...}` interpolation. Rather than embedding a JS engine
//! (`evalexpr` lacks `.contains()`, `rhai` is not JS, `boa_engine` /
//! `deno_core` are too large), the engine is a small hand-written AST +
//! recursive-descent parser + tree-walker evaluator.
//!
//! # Grammar (precedence low → high)
//!
//! ```text
//! or       = and  ("||" and)*
//! and      = eq   ("&&" eq)*
//! eq       = rel  (("==" | "!=") rel)*
//! rel      = unary (("<" | "<=" | ">" | ">=") unary)*
//! unary    = "!" unary | postfix
//! postfix  = primary (".contains" "(" expr ")")*
//! primary  = literal | varRef | "(" expr ")"
//! literal  = string | number | "true" | "false" | "null"
//! varRef   = "output" ("." Ident | "[" string "]")+
//! ```
//!
//! Arithmetic, ternary, function definitions, object literals, string
//! concatenation, and chained methods are **not** supported and raise
//! [`ExprError::UnsupportedPattern`] rather than silently no-op.
//!
//! Relational operators arrived late: `02-yaml-reference` had been
//! printing `assertTrue: ${output.userCount > 0}` while `>` did not
//! even lex, so the documented example failed before it could be
//! wrong. They compare two numbers or two strings and refuse any other
//! two values, for the same reason the rest of this file refuses what it
//! does not implement.
//!
//! A name that was never set is undefined, not an error; what a caller does
//! with an expression that comes to it is the caller's.

use std::collections::BTreeMap;
use std::fmt;

mod lex;
use lex::*;
mod parse;
use parse::*;
mod eval;
use eval::*;
pub(crate) use eval::{Evaluated, Read, defined};

/// Runtime value within the expr engine. Minimal subset (Null / Bool /
/// Number / String) — the full `serde_json` value is not pulled in; a
/// `From<&serde_json::Value>` blanket conversion is sufficient since
/// the output store is `BTreeMap<String, Value>`.
#[derive(Clone, PartialEq)]
pub enum Value {
    /// `null` literal.
    Null,
    /// `true` / `false` literal.
    Bool(bool),
    /// f64 number literal.
    Number(f64),
    /// quoted string literal or output store string value.
    String(String),
}

/// A string can be a variable's, and that a secret: only whether it is empty
/// is said.
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.write_str("Null"),
            Value::Bool(b) => f.debug_tuple("Bool").field(b).finish(),
            Value::Number(n) => f.debug_tuple("Number").field(n).finish(),
            Value::String(s) if s.is_empty() => f.write_str("String(\"\")"),
            Value::String(_) => f.write_str("String(..)"),
        }
    }
}

impl Value {
    /// JS-truthy semantics: false / null / 0 / "" → falsy; else truthy.
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0 && !n.is_nan(),
            Value::String(s) => !s.is_empty(),
        }
    }

    /// Stringify for template substitution (`${output.x}` → "value").
    pub fn to_template_string(&self) -> String {
        match self {
            Value::Null => "null".to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => {
                if n.fract() == 0.0 && n.is_finite() {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Value::String(s) => s.clone(),
        }
    }
}

/// Evaluation context: holds the output store (yaml flow-level
/// globals) + env store (`--env KEY=VAL` from the CLI + the inherited
/// process env). Output starts empty; `as: name` writes populate it.
///
/// Variable lookup priority: bare `${NAME}` first checks `output` (for
/// flow-captured aliases like `${output.email}`), then `env` (for
/// external-consumer keys such as `${E2E_EMAIL}` / `${IMAP_PASSWORD}`).
#[derive(Clone, Default)]
pub struct Context {
    pub output: BTreeMap<String, Value>,
    pub env: BTreeMap<String, String>,
}

/// A variable's value can be a secret: `env` is said by its names.
impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Context { output, env } = self;
        f.debug_struct("Context")
            .field("output", output)
            .field("env", &env.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// Errors surfaced from the engine. AI-readable: snippet + hint feed
/// into the runtime DriverError message + suggestions.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprError {
    EmptyExpression,
    UnexpectedToken { snippet: String },
    UndefinedVariable { path: String },
    UnsupportedPattern { snippet: String, hint: String },
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExprError::EmptyExpression => write!(f, "empty expression"),
            ExprError::UnexpectedToken { snippet } => {
                write!(f, "unexpected token: {snippet}")
            }
            ExprError::UndefinedVariable { path } => {
                write!(f, "undefined variable: {path}")
            }
            ExprError::UnsupportedPattern { snippet, hint } => {
                write!(f, "unsupported expression pattern '{snippet}': {hint}")
            }
        }
    }
}

impl std::error::Error for ExprError {}

const UNSUPPORTED_HINT: &str = "yaml expression engine supports == != && || ! () output.x .contains(); arithmetic / ternary / function / string-concat are not supported. Rewrite using literals or split into steps.";

// --------------------------------------------------------------------
// Public entry
// --------------------------------------------------------------------

/// Parse and evaluate `src` against `ctx`. One-shot entry — caller does
/// not see the AST.
pub(crate) fn parse_and_eval(src: &str, ctx: &Context) -> Result<Evaluated, ExprError> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return Err(ExprError::EmptyExpression);
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return Err(ExprError::EmptyExpression);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let expr = parser.parse_or()?;
    // tokens left unconsumed → unexpected trailing tokens.
    if parser.pos < parser.tokens.len() {
        return Err(ExprError::UnexpectedToken {
            snippet: format!("{:?}", parser.tokens[parser.pos]),
        });
    }
    evaluate(&expr, ctx)
}

// --------------------------------------------------------------------
// Unit tests (in-module; the expr engine is pure Rust — no I/O, no async).
// --------------------------------------------------------------------

#[cfg(test)]
mod tests;

#[cfg(test)]
mod relational_tests {
    use super::*;

    fn ctx_with(key: &str, v: Value) -> Context {
        let mut out = BTreeMap::new();
        out.insert(key.to_string(), v);
        Context {
            output: out,
            env: BTreeMap::new(),
        }
    }

    fn eval_str(src: &str, ctx: &Context) -> Result<Value, ExprError> {
        parse_and_eval(src, ctx).and_then(|e| defined(e.read))
    }

    #[test]
    fn numbers_compare_by_value() {
        let ctx = ctx_with("n", Value::Number(5.0));
        for (src, expected) in [
            ("output.n > 0", true),
            ("output.n > 5", false),
            ("output.n >= 5", true),
            ("output.n < 10", true),
            ("output.n <= 4", false),
        ] {
            assert_eq!(
                eval_str(src, &ctx).expect(src),
                Value::Bool(expected),
                "{src}"
            );
        }
    }

    #[test]
    fn strings_compare_in_order() {
        let ctx = ctx_with("s", Value::String("banana".into()));
        assert_eq!(
            eval_str("output.s > \"apple\"", &ctx).expect("gt"),
            Value::Bool(true)
        );
        assert_eq!(
            eval_str("output.s < \"apple\"", &ctx).expect("lt"),
            Value::Bool(false)
        );
    }

    /// A number against a string is refused, not coerced.
    ///
    /// JS would answer, by converting one side, and an assertion that
    /// quietly answers on a reading its author did not intend is worse
    /// than one that refuses.
    #[test]
    fn mixed_types_are_refused() {
        let ctx = ctx_with("n", Value::Number(5.0));
        let err = eval_str("output.n > \"apple\"", &ctx).expect_err("mixed");
        assert!(
            matches!(err, ExprError::UnsupportedPattern { .. }),
            "expected UnsupportedPattern, got {err:?}"
        );
    }

    /// Relational binds tighter than equality, so this groups as
    /// `(n > 3) == true` rather than `n > (3 == true)`.
    #[test]
    fn relational_binds_tighter_than_equality() {
        let ctx = ctx_with("n", Value::Number(5.0));
        assert_eq!(
            eval_str("output.n > 3 == true", &ctx).expect("precedence"),
            Value::Bool(true)
        );
    }

    /// The example `02-yaml-reference` prints.
    #[test]
    fn the_documented_assert_true_expression_evaluates() {
        let ctx = ctx_with("userCount", Value::Number(3.0));
        assert_eq!(
            eval_str("output.userCount > 0", &ctx).expect("documented"),
            Value::Bool(true)
        );
    }
}
