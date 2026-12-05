//! Assertions, waits, bounds and signals.

use crate::parser::*;

pub(crate) fn parse_assert_visible(v: &Value) -> Result<Step, ParseError> {
    let selector = match v {
        Value::String(s) => Selector::Text {
            text: text_to_pattern(s),
            modifiers: Modifiers::default(),
        },
        Value::Mapping(_) => visible_to_selector(v)?,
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
            let ms = map
                .get(Value::String("timeout".into()))
                .and_then(Value::as_u64)
                .ok_or_else(|| ParseError::InvalidValue {
                    field: "waitForAnimationToEnd".into(),
                    reason: "map form expects a `timeout` key with integer ms".into(),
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
        Value::Mapping(_) => visible_to_selector(v)?,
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
    let into = map
        .get(Value::String("into".into()))
        .and_then(Value::as_str)
        .ok_or_else(|| ParseError::MissingField("extractWithAI.into".into()))?
        .to_string();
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
// runtime walks expand_template + expr engine + truthy check.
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
    let (selector, map) = split_bounds_mapping(v, "rememberBounds", &["as"])?;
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
    let (selector, map) = split_bounds_mapping(v, "assertBoundsUnchanged", &["was", "within"])?;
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
    let (selector, map) = split_bounds_mapping(v, "neverVisible", &["during", "optional"])?;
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

/// `expect:` verb dispatcher. Recognizes:
///
/// - `expect: { signal: {...} }` → [`Step::ExpectSignal`]
/// - `expect: { signals: [...], order: strict, ... }` → [`Step::ExpectSignals`]
/// - `expect: { logClean: true }` → [`Step::ExpectLogClean`]
/// - `expect: { visible: <selector>, timeoutMs?: N }` → [`Step::ExtendedWaitUntil`]
///   (or [`Step::AssertVisible`] when `timeoutMs` is absent) — this is the
///   canonical form emitted by `smix migrate` for `extendedWaitUntil` and
///   the `expect: { visible: ... }` shorthand
/// - `expect: { notVisible: <selector>, timeoutMs?: N }` → [`Step::ExtendedWaitUntil`]
///   with `expect_visible: false` (or [`Step::AssertNotVisible`] when
///   `timeoutMs` is absent)
///
/// Anything else falls through to `assertVisible` for maestro's
/// `expect: <selector>` alias (bare string or top-level `{text|id}`).
pub(crate) fn parse_expect(value: &Value) -> Result<Step, ParseError> {
    if let Value::Mapping(m) = value {
        if let Some(signal) = m.get(Value::String("signal".into())) {
            return parse_expect_signal(signal, m);
        }
        if let Some(signals) = m.get(Value::String("signals".into())) {
            return parse_expect_signals(signals, m);
        }
        if let Some(Value::Bool(true)) = m.get(Value::String("logClean".into())) {
            return Ok(Step::ExpectLogClean);
        }
        let timeout_ms = m
            .get(Value::String("timeoutMs".into()))
            .and_then(Value::as_u64);
        if let Some(visible) = m.get(Value::String("visible".into())) {
            let selector = visible_to_selector(visible)?;
            return Ok(match timeout_ms {
                Some(timeout_ms) => Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
                    selector,
                    timeout_ms,
                    expect_visible: true,
                }),
                None => Step::AssertVisible(crate::AssertVisibleArgs { selector }),
            });
        }
        if let Some(not_visible) = m.get(Value::String("notVisible".into())) {
            let selector = visible_to_selector(not_visible)?;
            return Ok(match timeout_ms {
                Some(timeout_ms) => Step::ExtendedWaitUntil(crate::ExtendedWaitUntilArgs {
                    selector,
                    timeout_ms,
                    expect_visible: false,
                }),
                None => Step::AssertNotVisible(crate::AssertNotVisibleArgs { selector }),
            });
        }
    }
    parse_assert_visible(value)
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
            let regex = mm
                .get(Value::String("regex".into()))
                .and_then(|v| v.as_str().map(String::from))
                .ok_or_else(|| ParseError::MissingField("expect.signal.regex".into()))?;
            let level = mm
                .get(Value::String("level".into()))
                .and_then(|v| v.as_str().map(String::from));
            let timeout = mm
                .get(Value::String("timeoutMs".into()))
                .and_then(|v| v.as_u64());
            let window = mm
                .get(Value::String("window".into()))
                .and_then(parse_signal_window);
            (regex, level, timeout, window)
        }
        _ => {
            return Err(ParseError::InvalidValue {
                field: "expect.signal".into(),
                reason: "expected string or mapping".into(),
            });
        }
    };
    // Outer-level `timeoutMs` overrides inner (matches maestro style
    // for `extendedWaitUntil`).
    let outer_timeout = outer
        .get(Value::String("timeoutMs".into()))
        .and_then(|v| v.as_u64());
    let timeout_ms = outer_timeout.or(sig_timeout).unwrap_or(8000);
    let window = outer
        .get(Value::String("window".into()))
        .and_then(parse_signal_window)
        .or(sig_window)
        .unwrap_or_default();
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
                let regex = mm
                    .get(Value::String("regex".into()))
                    .and_then(|v| v.as_str().map(String::from))
                    .ok_or_else(|| {
                        ParseError::MissingField(format!("expect.signals[{i}].regex"))
                    })?;
                let level = mm
                    .get(Value::String("level".into()))
                    .and_then(|v| v.as_str().map(String::from));
                crate::SignalMatch { regex, level }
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
    let order = outer
        .get(Value::String("order".into()))
        .and_then(|v| v.as_str())
        .map(|s| match s.to_lowercase().as_str() {
            "strict" => crate::SignalOrderKind::Strict,
            _ => crate::SignalOrderKind::Any,
        })
        .unwrap_or_default();
    let timeout_ms = outer
        .get(Value::String("timeoutMs".into()))
        .and_then(|v| v.as_u64())
        .unwrap_or(30_000);
    let window = outer
        .get(Value::String("window".into()))
        .and_then(parse_signal_window)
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
        Value::Mapping(m) => {
            let id = m
                .get(Value::String("id".into()))
                .and_then(|v| v.as_str().map(String::from))
                .ok_or_else(|| ParseError::MissingField("fixture.id".into()))?;
            let timeout_ms = m
                .get(Value::String("timeoutMs".into()))
                .and_then(|v| v.as_u64());
            Ok(Step::Fixture(crate::FixtureArgs { id, timeout_ms }))
        }
        _ => Err(ParseError::InvalidValue {
            field: "fixture".into(),
            reason: "expected string (id) or mapping {id, timeoutMs}".into(),
        }),
    }
}

pub(crate) fn parse_signal_window(value: &Value) -> Option<crate::SignalWindow> {
    if let Value::Mapping(m) = value {
        if let Some(n) = m
            .get(Value::String("sinceStep".into()))
            .and_then(|v| v.as_u64())
        {
            return Some(crate::SignalWindow::SinceStep {
                since_step: n as usize,
            });
        }
        if let Some(n) = m
            .get(Value::String("lastMs".into()))
            .and_then(|v| v.as_u64())
        {
            return Some(crate::SignalWindow::LastMs { last_ms: n });
        }
        if m.get(Value::String("sinceRun".into())).is_some() {
            return Some(crate::SignalWindow::SinceRun);
        }
    } else if let Value::String(s) = value {
        // Shorthand: `window: sinceRun`
        return match s.as_str() {
            "sinceRun" => Some(crate::SignalWindow::SinceRun),
            _ => None,
        };
    }
    None
}
