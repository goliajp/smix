//! Assertions, waits, bounds and signals.

use crate::parser::*;

pub(crate) fn parse_assert_visible(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => selector_under(v, "assertVisible")?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "assertVisible".into(),
                reason: format!("expected string or map, got {other:?}"),
            });
        }
    };
    Ok(Step::AssertVisible(crate::AssertVisibleArgs { selector }))
}

// Three yaml forms, one meaning: wait for the screen to stop moving,
// giving up after N ms.
//   - bare `- waitForAnimationToEnd`            → 400 ms (maestro default)
//   - numeric `- waitForAnimationToEnd: 500`    → 500 ms
//   - maestro's map `- waitForAnimationToEnd: { timeout: 5000 }`
//
// The number is a ceiling in every form. It used to be a sleep, which
// meant the verb charged for an animation whether or not one ran.
pub(crate) fn parse_wait_for_animation_to_end(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::Null => Ok(Step::WaitForAnimationToEnd(
            crate::WaitForAnimationToEndArgs { ceiling_ms: 400 },
        )),
        Value::Number(_) => {
            let ms = v.as_u64().ok_or_else(|| ParseError::InvalidValue {
                field: "waitForAnimationToEnd".into(),
                reason: format!("expected u64 milliseconds, got {v:?}"),
            })?;
            Ok(Step::WaitForAnimationToEnd(
                crate::WaitForAnimationToEndArgs { ceiling_ms: ms },
            ))
        }
        Value::Mapping(map) => {
            let ms = opt_u64(map, "waitForAnimationToEnd", "timeout")?.ok_or_else(|| {
                ParseError::InvalidValue {
                    field: "waitForAnimationToEnd".into(),
                    reason: "map form expects a `timeout` key with integer ms".into(),
                }
            })?;
            Ok(Step::WaitForAnimationToEnd(
                crate::WaitForAnimationToEndArgs { ceiling_ms: ms },
            ))
        }
        other => Err(ParseError::InvalidValue {
            field: "waitForAnimationToEnd".into(),
            reason: format!(
                "expected null (bare form → 400 ms default), integer ms, or {{ timeout: ms }} map, got {other:?}"
            ),
        }),
    }
}

// AssertNotVisible accepts the same selector shapes as
// assertVisible (short string = text shortcut, full mapping = id / text
// / point disambiguation).
pub(crate) fn parse_assert_not_visible(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => selector_under(v, "assertNotVisible")?,
        other => {
            return Err(ParseError::InvalidValue {
                field: "assertNotVisible".into(),
                reason: format!("expected string or map, got {other:?}"),
            });
        }
    };
    Ok(Step::AssertNotVisible(crate::AssertNotVisibleArgs {
        selector,
    }))
}

pub(crate) fn parse_assert_condition(v: &Value) -> Result<Step, ParseError> {
    match v.as_str() {
        Some(condition) if !condition.trim().is_empty() => {
            Ok(Step::AssertCondition(crate::AssertConditionArgs {
                condition: condition.to_string(),
            }))
        }
        _ => Err(ParseError::InvalidValue {
            field: "assertCondition".into(),
            reason: "expected a plain-language condition, e.g. \"a red error toast is visible\""
                .into(),
        }),
    }
}

pub(crate) fn parse_extract_with_ai(v: &Value) -> Result<Step, ParseError> {
    let map = v.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "extractWithAI".into(),
        reason: "expected a mapping with `into` and `fields`".into(),
    })?;
    let into = required_str(map, "extractWithAI", "into")?.to_string();
    if into.trim().is_empty() {
        return Err(ParseError::InvalidValue {
            field: "extractWithAI.into".into(),
            reason: "expected a non-empty output key".into(),
        });
    }
    let seq = map
        .get(Value::String("fields".into()))
        .ok_or_else(|| ParseError::MissingField("extractWithAI.fields".into()))?
        .as_sequence()
        .ok_or_else(|| ParseError::InvalidValue {
            field: "extractWithAI.fields".into(),
            reason: "expected a list of field names".into(),
        })?
        .clone();
    let mut fields = Vec::with_capacity(seq.len());
    for item in &seq {
        let s = item.as_str().ok_or_else(|| ParseError::InvalidValue {
            field: "extractWithAI.fields".into(),
            reason: format!("expected a string field name, got {item:?}"),
        })?;
        fields.push(s.to_string());
    }
    if fields.is_empty() {
        return Err(ParseError::InvalidValue {
            field: "extractWithAI.fields".into(),
            reason: "expected at least one field name".into(),
        });
    }
    Ok(Step::ExtractWithAI(crate::ExtractWithAIArgs {
        into,
        fields,
    }))
}

// AssertTrue accepts a string literal (raw expression source).
// runtime strips a `${...}` around it, evaluates it and reads its truth.
pub(crate) fn parse_assert_true(v: &Value) -> Result<Step, ParseError> {
    match v {
        Value::String(s) => Ok(Step::AssertTrue(crate::AssertTrueArgs { expr: s.clone() })),
        Value::Bool(b) => Ok(Step::AssertTrue(crate::AssertTrueArgs {
            expr: b.to_string(),
        })),
        other => Err(ParseError::InvalidValue {
            field: "assertTrue".into(),
            reason: format!("expected string or bool, got {other:?}"),
        }),
    }
}

// `rememberBounds: { <selector>, as: name }`. smix's own verb.
pub(crate) fn parse_remember_bounds(v: &Value) -> Result<Step, ParseError> {
    let (selector, map) = selector_beside_own(v, "rememberBounds")?;
    let name = required_name(map, "rememberBounds", "as")?;
    Ok(Step::RememberBounds(crate::RememberBoundsArgs {
        selector,
        name,
    }))
}

// `assertBoundsUnchanged: { <selector>, was: name, within?: dp }`.
// smix's own verb. `within` is device-independent pixels per edge,
// default 0.
pub(crate) fn parse_assert_bounds_unchanged(v: &Value) -> Result<Step, ParseError> {
    let (selector, map) = selector_beside_own(v, "assertBoundsUnchanged")?;
    let was = required_name(map, "assertBoundsUnchanged", "was")?;
    let within_dp = match get_spelled(map, "within") {
        None => 0.0,
        Some(w) => match w.as_f64() {
            Some(n) if n >= 0.0 && n.is_finite() => n,
            _ => {
                return Err(ParseError::InvalidValue {
                    field: "assertBoundsUnchanged.within".into(),
                    reason: format!(
                        "expected a non-negative number of device-independent pixels, got {w:?}"
                    ),
                });
            }
        },
    };
    Ok(Step::AssertBoundsUnchanged(
        crate::AssertBoundsUnchangedArgs {
            selector,
            was,
            within_dp,
        },
    ))
}

// `neverVisible: { <selector>, during: [<steps>], optional? }`. smix's
// own verb. `optional` is a block's, as on `runFlow`; a block's `label`
// is not taken, because here `label:` already means what it means on
// every verb with a selector — the element's accessibility label — and
// one key cannot name two things.
pub(crate) fn parse_never_visible(v: &Value) -> Result<Step, ParseError> {
    let (selector, map) = selector_beside_own(v, "neverVisible")?;
    let Some(steps) = get_spelled(map, "during") else {
        return Err(ParseError::InvalidValue {
            field: "neverVisible.during".into(),
            reason: "`during` is required: it is the steps the watch spans".into(),
        });
    };
    let during = parse_step_sequence(steps, "neverVisible.during")?;
    if during.is_empty() {
        // A span of no steps is a watch over no time: it would pass
        // having looked at nothing.
        return Err(ParseError::InvalidValue {
            field: "neverVisible.during".into(),
            reason: "`during` is empty: a watch needs at least one step to span".into(),
        });
    }
    let mut own = serde_norway::Mapping::new();
    if let Some(o) = get_spelled(map, "optional") {
        own.insert(Value::String("optional".into()), o.clone());
    }
    let opts = parse_block_options(&own, "neverVisible")?;
    Ok(Step::NeverVisible(crate::NeverVisibleArgs {
        selector,
        during,
        opts,
    }))
}

/// `expect:`, routed by the key that picks the form
/// (`smix_verbs::EXPECT_FORMS`):
///
/// - `signal: {...}` → [`Step::ExpectSignal`]
/// - `signals: [...]`, with `order` → [`Step::ExpectSignals`]
/// - `logClean: true` → [`Step::ExpectLogClean`]
/// - `visible | notVisible: <selector>` → [`Step::ExtendedWaitUntil`] with
///   `timeoutMs`, an assert without it
///
/// Without any of them the value is a selector, as in `assertVisible`.
pub(crate) fn parse_expect(value: &Value) -> Result<Step, ParseError> {
    let form = value.as_mapping().and_then(|m| {
        let lead = smix_verbs::EXPECT_FORMS
            .iter()
            .find(|(lead, _)| m.contains_key(Value::String((*lead).into())))?;
        Some((m, lead.0, lead.1))
    });
    let Some((m, lead, keys)) = form else {
        if let Some(m) = value.as_mapping() {
            needs_its_form(m, "expect", smix_verbs::EXPECT_FORMS)?;
        }
        return parse_assert_visible(value);
    };
    let beside: Vec<&str> = keys.iter().copied().filter(|k| *k != lead).collect();
    with_lead(m, "expect", lead, &beside)?;
    let given = &m[&Value::String(lead.into())];
    let timeout_ms = opt_u64(m, "expect", "timeoutMs")?;
    let waited = |selector: Selector, expect_visible: bool| match timeout_ms {
        Some(timeout_ms) => Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
            selector,
            timeout_ms,
            expect_visible,
        }),
        None if expect_visible => Step::AssertVisible(crate::AssertVisibleArgs { selector }),
        None => Step::AssertNotVisible(crate::AssertNotVisibleArgs { selector }),
    };
    match lead {
        "signal" => parse_expect_signal(given, m),
        "signals" => parse_expect_signals(given, m),
        "logClean" if given.as_bool() == Some(true) => Ok(Step::ExpectLogClean),
        "logClean" => Err(ParseError::InvalidValue {
            field: "expect.logClean".into(),
            reason: format!("expected `true`, got {given:?}"),
        }),
        "visible" => Ok(waited(selector_under(given, "expect.visible")?, true)),
        "notVisible" => Ok(waited(selector_under(given, "expect.notVisible")?, false)),
        _ => Ok(Step::ExtendedWaitUntilShown(
            crate::ExtendedWaitUntilShownArgs {
                shown: stays::parse_shown(given, "expect.shown")?,
                // how much of an element shows is settled by waiting, so
                // this form has no check without a wait
                timeout_ms: timeout_ms.ok_or_else(|| ParseError::InvalidValue {
                    field: "expect.timeoutMs".into(),
                    reason: "`shown` is waited for: give `timeoutMs`, the longest to wait".into(),
                })?,
            },
        )),
    }
}

/// A key written inside `signal` and beside it: one of the two would win
/// and the other be dropped.
fn once(inner: bool, outer: bool, key: &str) -> Result<(), ParseError> {
    if inner && outer {
        return Err(ParseError::InvalidValue {
            field: format!("expect.{key}"),
            reason: format!("`{key}` is given inside `signal` and beside it; keep one"),
        });
    }
    Ok(())
}

pub(crate) fn parse_expect_signal(
    signal: &Value,
    outer: &serde_norway::Mapping,
) -> Result<Step, ParseError> {
    // signal can be a bare string (short shorthand) or a mapping
    // {regex, level?, timeoutMs?, window?}.
    let (regex, level, sig_timeout, sig_window) = match signal {
        Value::String(s) => (s.clone(), None, None, None),
        Value::Mapping(mm) => {
            let field = "expect.signal";
            nested_keys(mm, field, "expect.signal")?;
            let regex = required_str(mm, field, "regex")?.to_string();
            let level = opt_str(mm, field, "level")?.map(String::from);
            let timeout = opt_u64(mm, field, "timeoutMs")?;
            let window = mm
                .get(Value::String("window".into()))
                .map(parse_signal_window)
                .transpose()?;
            (regex, level, timeout, window)
        }
        _ => {
            return Err(ParseError::InvalidValue {
                field: "expect.signal".into(),
                reason: "expected string or mapping".into(),
            });
        }
    };
    let outer_timeout = opt_u64(outer, "expect", "timeoutMs")?;
    once(sig_timeout.is_some(), outer_timeout.is_some(), "timeoutMs")?;
    let timeout_ms = outer_timeout.or(sig_timeout).unwrap_or(8000);
    let outer_window = outer
        .get(Value::String("window".into()))
        .map(parse_signal_window)
        .transpose()?;
    once(sig_window.is_some(), outer_window.is_some(), "window")?;
    let window = outer_window.or(sig_window).unwrap_or_default();
    Ok(Step::ExpectSignal(crate::ExpectSignalArgs {
        regex,
        level,
        timeout_ms,
        window,
    }))
}

pub(crate) fn parse_expect_signals(
    signals: &Value,
    outer: &serde_norway::Mapping,
) -> Result<Step, ParseError> {
    let list = signals
        .as_sequence()
        .ok_or_else(|| ParseError::InvalidValue {
            field: "expect.signals".into(),
            reason: "expected a list".into(),
        })?;
    let mut matchers = Vec::with_capacity(list.len());
    for (i, item) in list.iter().enumerate() {
        let m = match item {
            Value::String(s) => crate::SignalMatch {
                regex: s.clone(),
                level: None,
            },
            Value::Mapping(mm) => {
                let field = format!("expect.signals[{i}]");
                nested_keys(mm, &field, "expect.signals[]")?;
                crate::SignalMatch {
                    regex: required_str(mm, &field, "regex")?.to_string(),
                    level: opt_str(mm, &field, "level")?.map(String::from),
                }
            }
            _ => {
                return Err(ParseError::InvalidValue {
                    field: format!("expect.signals[{i}]"),
                    reason: "expected string or mapping".into(),
                });
            }
        };
        matchers.push(m);
    }
    let order = match opt_str(outer, "expect", "order")? {
        None => crate::SignalOrderKind::default(),
        Some(s) if s.eq_ignore_ascii_case("strict") => crate::SignalOrderKind::Strict,
        Some(s) if s.eq_ignore_ascii_case("any") => crate::SignalOrderKind::Any,
        Some(other) => {
            return Err(ParseError::InvalidValue {
                field: "expect.order".into(),
                reason: format!("expected strict or any, got `{other}`"),
            });
        }
    };
    let timeout_ms = opt_u64(outer, "expect", "timeoutMs")?.unwrap_or(30_000);
    let window = outer
        .get(Value::String("window".into()))
        .map(parse_signal_window)
        .transpose()?
        .unwrap_or_default();
    Ok(Step::ExpectSignals(crate::ExpectSignalsArgs {
        signals: matchers,
        order,
        timeout_ms,
        window,
    }))
}

/// `- fixture: <id>` short form OR
/// `- fixture: {id: <>, timeoutMs: <>}` long form.
pub(crate) fn parse_fixture(value: &Value) -> Result<Step, ParseError> {
    match value {
        Value::String(id) => Ok(Step::Fixture(crate::FixtureArgs {
            id: id.clone(),
            timeout_ms: None,
        })),
        Value::Mapping(m) => Ok(Step::Fixture(crate::FixtureArgs {
            id: required_str(m, "fixture", "id")?.to_string(),
            timeout_ms: opt_u64(m, "fixture", "timeoutMs")?,
        })),
        _ => Err(ParseError::InvalidValue {
            field: "fixture".into(),
            reason: "expected string (id) or mapping {id, timeoutMs}".into(),
        }),
    }
}

/// `window: sinceRun`, `{ sinceStep: N }` or `{ lastMs: N }`.
pub(crate) fn parse_signal_window(value: &Value) -> Result<crate::SignalWindow, ParseError> {
    use crate::SignalWindow::{LastMs, SinceRun, SinceStep};
    let field = "expect.window";
    let bad = || ParseError::InvalidValue {
        field: field.into(),
        reason: format!(
            "expected `sinceRun`, `{{ sinceStep: N }}` or `{{ lastMs: N }}`, got {value:?}"
        ),
    };
    let Some(map) = value.as_mapping() else {
        return match value.as_str() {
            Some("sinceRun") => Ok(SinceRun),
            _ => Err(bad()),
        };
    };
    nested_keys(map, field, "expect.window")?;
    let mut entries = map.iter();
    let (Some((key, n)), None) = (entries.next(), entries.next()) else {
        return Err(bad());
    };
    match (key_spelling(key).as_str(), n.as_u64()) {
        // the whole run has no number to give
        ("sinceRun", None) if n.is_null() => Ok(SinceRun),
        ("sinceStep", Some(n)) => Ok(SinceStep {
            since_step: n as usize,
        }),
        ("lastMs", Some(last_ms)) => Ok(LastMs { last_ms }),
        _ => Err(bad()),
    }
}
