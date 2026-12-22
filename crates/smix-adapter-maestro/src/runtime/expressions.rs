//! Reading the `${…}` of a flow: in a text, which has to come to something
//! to write, and in a condition, which a name never set decides like any
//! other value. Either way the step says such a name once.

use super::*;

/// What a placeholder that comes to undefined does to the text around it.
#[derive(Clone, Copy)]
enum Undefined {
    /// The letters `undefined` would reach an app or a comparison.
    Refused,
    /// The letters, which is what maestro reads a condition from.
    Written,
}

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// Expand the `${expr}` placeholders of a text; the rest is kept as it
    /// is. One that comes to undefined fails the step by the name. `at` is
    /// the key the text stands under.
    pub(crate) fn expand_template(
        &mut self,
        src: &str,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<String, RunError> {
        let (text, never_set) = self.expand(src, Undefined::Refused)?;
        self.note_never_set(&never_set, at, warnings);
        Ok(text)
    }

    /// Expand the placeholders of a condition, for
    /// [`script_condition_holds`] to read, and the names never set in them.
    pub(crate) fn expand_condition(
        &mut self,
        src: &str,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<(String, Vec<String>), RunError> {
        let (text, never_set) = self.expand(src, Undefined::Written)?;
        self.note_never_set(&never_set, at, warnings);
        Ok((text, never_set))
    }

    /// Evaluate a raw expression, with or without `${…}` around it.
    pub(crate) fn eval_expression(
        &mut self,
        src: &str,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<crate::Evaluated, RunError> {
        let trimmed = src.trim();
        let inner = if trimmed.starts_with("${") && trimmed.ends_with('}') {
            &trimmed[2..trimmed.len() - 1]
        } else {
            trimmed
        };
        let evaluated = crate::expr_eval(inner, &self.names())
            .map_err(|e| expression_error(&format!("`{src}`"), &e))?;
        self.note_never_set(&evaluated.never_set(), at, warnings);
        Ok(evaluated)
    }

    /// Warn with `warning` unless this run already has.
    pub(crate) fn warn_once(&mut self, warning: String, warnings: &mut Vec<String>) {
        if !self.said_once.contains(&warning) {
            self.said_once.push(warning.clone());
            warnings.push(warning);
        }
    }

    fn note_never_set(&mut self, names: &[String], at: &str, warnings: &mut Vec<String>) {
        for name in names {
            let file = self.run_stack.last().cloned();
            let place = (file, self.running_at, at.to_string(), name.clone());
            if self.said_never_set.insert(place) {
                let step = self.running_step;
                let said =
                    format!("step {step}, {at}: `{name}` was never set, so it reads as undefined");
                self.said_once.push(said.clone());
                warnings.push(said);
            }
        }
    }

    fn names(&self) -> crate::ExprContext {
        crate::ExprContext {
            output: self.output.clone(),
            env: self.env.clone(),
        }
    }

    /// `src` with its placeholders expanded, and the names never set that
    /// they met.
    fn expand(&self, src: &str, undefined: Undefined) -> Result<(String, Vec<String>), RunError> {
        let mut out = String::new();
        let mut never_set = Vec::new();
        let bytes = src.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'$' && bytes[i + 1] == b'{' {
                let mut j = i + 2;
                let mut depth = 1usize;
                while j < bytes.len() && depth > 0 {
                    if bytes[j] == b'{' {
                        depth += 1;
                    } else if bytes[j] == b'}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    j += 1;
                }
                if j >= bytes.len() || depth != 0 {
                    return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!("unterminated ${{...}} in template: {src}"),
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    })));
                }
                let inner = std::str::from_utf8(&bytes[i + 2..j]).unwrap_or("");
                let failed = |e| expression_error(&format!("template `${{{inner}}}`"), &e);
                let evaluated = crate::expr_eval(inner, &self.names()).map_err(failed)?;
                never_set.extend(evaluated.never_set());
                match (undefined, evaluated.read) {
                    (Undefined::Written, crate::Read::Undefined(_)) => out.push_str("undefined"),
                    (_, read) => {
                        let value = crate::defined(read).map_err(failed)?;
                        out.push_str(&value.to_template_string());
                    }
                }
                i = j + 1;
            } else {
                let rest = &src[i..];
                let end = rest.find("${").unwrap_or(rest.len());
                out.push_str(&rest[..end]);
                i += end;
            }
        }
        Ok((out, never_set))
    }
}

/// The names never set, for the end of a sentence that quotes the expression;
/// empty for none.
pub(crate) fn never_set_words(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [name] => format!(" (`{name}` was never set)"),
        names => format!(" (`{}` were never set)", names.join("` and `")),
    }
}

fn expression_error(place: &str, e: &crate::expr::ExprError) -> RunError {
    RunError::Sdk(ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!("expression error in {place}: {e}"),
        suggestions: vec![format!("{e}")],
        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
    }))
}
