//! Flow control: subflows, conditions, repeat, retry, scripts and step lists.

use crate::parser::*;

pub(crate) fn parse_run_flow(v: &Value) -> Result<Step, ParseError> {
    match v {
        // short form: `runFlow: ../path.yaml`
        Value::String(s) => Ok(Step::RunFlow(s.clone())),
        // full forms:
        //   - `runFlow: { when: { visible }, file, as }`        → RunFlowConditional
        //   - `runFlow: { when: { visible }, commands: [...] }` → RunFlowInline
        Value::Mapping(map) => {
            reject_unknown_keys(map, "runFlow", "runFlow", RUN_FLOW_KEYS, &[])?;
            let has_file = map.get(Value::String("file".into())).is_some();
            let has_commands = map.get(Value::String("commands".into())).is_some();
            if has_file && has_commands {
                return Err(ParseError::InvalidValue {
                    field: "runFlow".into(),
                    reason: "expected exactly one of `file` or `commands`, got both".into(),
                });
            }

            let when = match map.get(Value::String("when".into())) {
                Some(w) => Some(parse_condition(w, "runFlow.when")?),
                None => None,
            };
            let env = match map.get(Value::String("env".into())) {
                Some(e) => parse_block_env(e, "runFlow.env")?,
                None => Vec::new(),
            };
            let opts = parse_block_options(map, "runFlow")?;

            if has_commands {
                // Inline commands form (maestro YamlRunFlow's
                // `commands:` alternative). `as:` is rejected here —
                // alias capture is tied to subflow pasteboard handoff,
                // which inline body has no boundary for.
                if map.get(Value::String("as".into())).is_some() {
                    return Err(ParseError::InvalidValue {
                        field: "runFlow.as".into(),
                        reason:
                            "`as` alias is only valid with `runFlow.file`, not inline `commands`"
                                .into(),
                    });
                }
                let commands_val = map
                    .get(Value::String("commands".into()))
                    .expect("has_commands true");
                let steps = parse_step_sequence(commands_val, "runFlow.commands")?;
                return Ok(Step::RunFlowInline(crate::RunFlowInlineArgs {
                    when,
                    steps,
                    env,
                    opts,
                }));
            }

            let file = map
                .get(Value::String("file".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::MissingField("runFlow.file OR runFlow.commands".into()))?
                .to_string();

            // `as: <name>` outputs alias capture.
            let as_name = match map.get(Value::String("as".into())) {
                None => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(other) => {
                    return Err(ParseError::InvalidValue {
                        field: "runFlow.as".into(),
                        reason: format!("expected string output alias name, got {other:?}"),
                    });
                }
            };

            Ok(Step::RunFlowConditional(crate::RunFlowConditionalArgs {
                file,
                when,
                as_name,
                env,
                opts,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "runFlow".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

pub(crate) const RUN_FLOW_KEYS: &[&str] =
    &["file", "commands", "when", "as", "env", "label", "optional"];

pub(crate) const REPEAT_KEYS: &[&str] = &["times", "while", "commands", "label", "optional"];

/// maestro's `YamlRunScript` keys, all five of them.
pub(crate) const RUN_SCRIPT_KEYS: &[&str] = &["file", "env", "when", "label", "optional"];

/// maestro's own reading of `when.optional`: it is a field of
/// `YamlCondition` that `toCondition` never copies, so it does nothing.
pub(crate) const CONDITION_REFUSED: &[(&str, &str)] = &[(
    "optional",
    "maestro accepts `when.optional` but never applies it (`YamlFluentCommand.toCondition` drops it); \
     put `optional: true` on the `runFlow` / `repeat` itself",
)];

// One condition shape for `runFlow.when` and `repeat.while`.
pub(crate) fn parse_condition(v: &Value, field: &str) -> Result<FlowCondition, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: field.into(),
        reason: "expected a mapping".into(),
    })?;
    reject_unknown_keys(
        map,
        field,
        "condition",
        crate::CONDITION_KEYS,
        CONDITION_REFUSED,
    )?;
    let selector_at = |key: &str| -> Result<Option<Selector>, ParseError> {
        match map.get(Value::String(key.into())) {
            Some(v) => selector_under(v, &format!("{field}.{key}")).map(Some),
            None => Ok(None),
        }
    };
    let platform = match map.get(Value::String("platform".into())) {
        Some(p) => Some(parse_condition_platform(p, &format!("{field}.platform"))?),
        None => None,
    };
    let script = match get_spelled(map, "true") {
        Some(v) => Some(scalar_text(v, &format!("{field}.true"))?.trim().to_string()),
        None => None,
    };
    let label = match map.get(Value::String("label".into())) {
        Some(v) => Some(string_value(v, &format!("{field}.label"))?),
        None => None,
    };
    let condition = FlowCondition {
        platform,
        visible: selector_at("visible")?,
        not_visible: selector_at("notVisible")?,
        script,
        label,
    };
    if condition.platform.is_none()
        && condition.visible.is_none()
        && condition.not_visible.is_none()
        && condition.script.is_none()
    {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason:
                "no condition to check: a condition that always holds is a typo, not an intent; \
                     name at least one of platform, visible, notVisible, true"
                    .into(),
        });
    }
    Ok(condition)
}

pub(crate) fn parse_condition_platform(
    v: &Value,
    field: &str,
) -> Result<crate::ConditionPlatform, ParseError> {
    use crate::ConditionPlatform::{Android, Ios, Web};
    let raw = string_value(v, field)?;
    [(Android, "Android"), (Ios, "iOS"), (Web, "Web")]
        .into_iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(&raw))
        .map(|(p, _)| p)
        .ok_or_else(|| ParseError::InvalidValue {
            field: field.into(),
            reason: format!("expected one of Android, iOS, Web (any case), got `{raw}`"),
        })
}

pub(crate) fn parse_block_env(v: &Value, field: &str) -> Result<Vec<(String, String)>, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: field.into(),
        reason: "expected a mapping of names to values".into(),
    })?;
    map.iter()
        .map(|(k, v)| {
            let name = key_spelling(k);
            let value = scalar_text(v, &format!("{field}.{name}"))?;
            Ok((name, value))
        })
        .collect()
}

// `repeat: { while|times, commands }`.
// Selector-style while (`while: { visible: <sel> }`) is accepted as
// `RepeatMode::WhileVisible`.
pub(crate) fn parse_repeat(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "repeat".into(),
        reason: "expected a mapping".into(),
    })?;
    reject_unknown_keys(map, "repeat", "repeat", REPEAT_KEYS, &[])?;
    let commands_val = map
        .get(Value::String("commands".into()))
        .ok_or_else(|| ParseError::MissingField("repeat.commands".into()))?;
    let commands = parse_step_sequence(commands_val, "repeat.commands")?;
    // Both, either, or neither — maestro takes the first three and
    // treats the fourth as `while true, Int.MAX_VALUE` times. smix
    // refuses neither-of-them: a loop that names no count and no
    // condition has not said when to stop, and the runtime's iteration
    // cap would be answering that question on the author's behalf.
    let times = match map.get(Value::String("times".into())) {
        None => None,
        Some(v) => {
            let n = v.as_u64().ok_or_else(|| ParseError::InvalidValue {
                field: "repeat.times".into(),
                reason: "expected unsigned integer".into(),
            })?;
            if n > u32::MAX as u64 {
                return Err(ParseError::InvalidValue {
                    field: "repeat.times".into(),
                    reason: format!("times {n} exceeds u32::MAX"),
                });
            }
            Some(n as u32)
        }
    };
    let (while_, while_expr) = match map.get(Value::String("while".into())) {
        None => (None, None),
        // The string form is smix's own; maestro's `while` is a
        // condition mapping.
        Some(Value::String(expr)) => (None, Some(expr.clone())),
        Some(w @ Value::Mapping(_)) => (Some(Box::new(parse_condition(w, "repeat.while")?)), None),
        Some(other) => {
            return Err(ParseError::InvalidValue {
                field: "repeat.while".into(),
                reason: format!(
                    "expected string expression or `{{ visible: <selector> }}` mapping, got {other:?}"
                ),
            });
        }
    };
    if times.is_none() && while_.is_none() && while_expr.is_none() {
        return Err(ParseError::InvalidValue {
            field: "repeat".into(),
            reason:
                "expected `times`, `while`, or both — with neither, nothing says when the loop ends"
                    .into(),
        });
    }
    Ok(Step::Repeat(crate::RepeatArgs {
        times,
        while_,
        while_expr,
        commands,
        opts: parse_block_options(map, "repeat")?,
    }))
}

// `retry: { maxRetries, commands }`.
pub(crate) fn parse_retry(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "retry".into(),
        reason: "expected a mapping".into(),
    })?;
    let max_retries = map
        .get(Value::String("maxRetries".into()))
        .and_then(Value::as_u64)
        .ok_or_else(|| ParseError::MissingField("retry.maxRetries".into()))?;
    if max_retries > u32::MAX as u64 {
        return Err(ParseError::InvalidValue {
            field: "retry.maxRetries".into(),
            reason: format!("maxRetries {max_retries} exceeds u32::MAX"),
        });
    }
    let commands_val = map
        .get(Value::String("commands".into()))
        .ok_or_else(|| ParseError::MissingField("retry.commands".into()))?;
    let commands = parse_step_sequence(commands_val, "retry.commands")?;
    Ok(Step::Retry(crate::RetryArgs {
        max_retries: max_retries as u32,
        commands,
    }))
}

// `runScript: <inline literal or path>`, or maestro's mapping form
// `{ file, env, when, label, optional }`. The parser accepts both so
// yaml stays portable with maestro; the runtime raises an explicit
// DriverError because there is no JS runtime behind it — except when
// `when:` says this device was never meant to run it, which is a skip.
pub(crate) fn parse_run_script(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::RunScript(crate::RunScriptArgs {
            source: s.clone(),
            when: None,
            env: Vec::new(),
            opts: BlockOptions::default(),
        })),
        Value::Mapping(map) => {
            reject_unknown_keys(map, "runScript", "runScript", RUN_SCRIPT_KEYS, &[])?;
            let source = map
                .get(Value::String("file".into()))
                .ok_or_else(|| ParseError::MissingField("runScript.file".into()))
                .and_then(|f| string_value(f, "runScript.file"))?;
            let when = match map.get(Value::String("when".into())) {
                None => None,
                Some(w) => Some(Box::new(parse_condition(w, "runScript.when")?)),
            };
            let env = match map.get(Value::String("env".into())) {
                None => Vec::new(),
                Some(e) => parse_block_env(e, "runScript.env")?,
            };
            Ok(Step::RunScript(crate::RunScriptArgs {
                source,
                when,
                env,
                opts: parse_block_options(map, "runScript")?,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "runScript".into(),
            reason: format!(
                "expected a string (inline source or file path) or a mapping with `file`, got {other:?}"
            ),
        }),
    }
}

// `webview_eval: "<js>"` (short) or
// `webview_eval: { js: "...", assert_eq: <json value> }` (full).
// Evals JS against the fixture-side WKWebView bridge.
pub(crate) fn parse_webview_eval(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => {
            if s.is_empty() {
                return Err(ParseError::InvalidValue {
                    field: "webview_eval".into(),
                    reason: "js must be non-empty".into(),
                });
            }
            Ok(Step::WebViewEval(crate::WebViewEvalArgs {
                js: s.clone(),
                assert_eq: None,
            }))
        }
        Value::Mapping(m) => {
            let js = m
                .get(Value::String("js".into()))
                .and_then(Value::as_str)
                .ok_or_else(|| ParseError::InvalidValue {
                    field: "webview_eval.js".into(),
                    reason: "js field required (string)".into(),
                })?;
            if js.is_empty() {
                return Err(ParseError::InvalidValue {
                    field: "webview_eval.js".into(),
                    reason: "js must be non-empty".into(),
                });
            }
            // assert_eq optional — accept any yaml value, convert to JSON
            // via serde_json::Value round-trip (yaml scalar / map / seq).
            let assert_eq = if let Some(raw) = m.get(Value::String("assert_eq".into())) {
                let json_str =
                    serde_norway::to_string(raw).map_err(|e| ParseError::InvalidValue {
                        field: "webview_eval.assert_eq".into(),
                        reason: format!("yaml→string conversion failed: {e}"),
                    })?;
                let json_val: serde_json::Value =
                    serde_norway::from_str(&json_str).map_err(|e| ParseError::InvalidValue {
                        field: "webview_eval.assert_eq".into(),
                        reason: format!("yaml→json parse failed: {e}"),
                    })?;
                Some(json_val)
            } else {
                None
            };
            Ok(Step::WebViewEval(crate::WebViewEvalArgs {
                js: js.to_string(),
                assert_eq,
            }))
        }
        other => Err(ParseError::InvalidValue {
            field: "webview_eval".into(),
            reason: format!("expected string or map, got {other:?}"),
        }),
    }
}

// `evalScript: <inline expression>`. Same graceful-unsupported
// handling as runScript.
pub(crate) fn parse_eval_script(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::EvalScript(crate::EvalScriptArgs {
            source: s.clone(),
        })),
        other => Err(ParseError::InvalidValue {
            field: "evalScript".into(),
            reason: format!("expected string expression, got {other:?}"),
        }),
    }
}

// Recursive helper: parse a yaml sequence of step items
// (used by repeat.commands / retry.commands).
pub(crate) fn parse_step_sequence(v: &Value, field: &str) -> Result<Vec<Step>, ParseError> {
    let seq = match v {
        Value::Sequence(s) => s,
        other => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!("expected sequence of steps, got {other:?}"),
            });
        }
    };
    let mut out = Vec::with_capacity(seq.len());
    for item in seq {
        out.push(parse_step_item(item)?);
    }
    Ok(out)
}
