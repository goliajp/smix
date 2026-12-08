//! Selector forms: role, pipes, fallback chains, anchored, `ocrText`, locale tables, text patterns.

use super::*;

// Parse the yaml `role:` value into a [`Role`] variant.
//
// The docs show docs-friendly lowercase forms
// (`role: button`, `role: textfield`, `role: checkbox`),
// but the wire schema uses camelCase (`textField`, `checkBox`).
// Accept BOTH — docs-friendly aliases are canonicalised to the
// camelCase wire form before dispatch. Unknown values return
// `ParseError::InvalidValue` with the full accepted list so the
// consumer sees exactly what smix speaks.
pub(crate) fn parse_role_yaml(v: &Value, ctx: &str) -> Result<Role, ParseError> {
    let s = v.as_str().ok_or_else(|| ParseError::InvalidValue {
        field: format!("{ctx}.role"),
        reason: format!("expected role name string, got {v:?}"),
    })?;
    // The vocabulary lives in smix-selector, next to Role, because yaml is
    // not the only surface people write roles into — MCP takes them too, and
    // two tables would drift.
    smix_selector::role_from_name(s).ok_or_else(|| ParseError::InvalidValue {
        field: format!("{ctx}.role"),
        reason: format!(
            "unknown role `{s}`; accepted: {}",
            smix_selector::ROLE_NAMES
        ),
    })
}

// Split a bare string on top-level `|` for the auto-OCR-fallback
// lift. Preserves the user's regex-OR intent while giving Apple
// Vision literal strings it can actually match.
//
// "Top-level" means we skip `|` inside `[...]` character classes
// and after `\` escapes. Any string without `|` returns a
// singleton [s]. Empty alternatives are filtered out — `'||A'`
// yields ['A'], not `['', '', 'A']`.
pub(crate) fn split_top_level_pipe(s: &str) -> Vec<&str> {
    if !s.contains('|') {
        return vec![s];
    }
    let bytes = s.as_bytes();
    let mut alts: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 1, // skip escaped char
            b'[' => depth += 1,
            b']' if depth > 0 => depth -= 1,
            b'|' if depth == 0 => {
                let slice = &s[start..i];
                if !slice.is_empty() {
                    alts.push(slice);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = &s[start..];
    if !tail.is_empty() {
        alts.push(tail);
    }
    if alts.is_empty() {
        // All-`|` string (e.g. `"||"`): degenerate. Return original
        // so callers still get a probe.
        alts.push(s);
    }
    alts
}

// `name:` beside `role:`, read like `text_to_pattern` reads a string.
pub(crate) fn parse_role_name_yaml(
    map: &serde_norway::Mapping,
    ctx: &str,
) -> Result<Option<Pattern>, ParseError> {
    let raw = match map.get(Value::String("name".into())) {
        Some(v) => v,
        None => return Ok(None),
    };
    let s = raw.as_str().ok_or_else(|| ParseError::InvalidValue {
        field: format!("{ctx}.name"),
        reason: format!("expected pattern string, got {raw:?}"),
    })?;
    Ok(Some(text_to_pattern(s)))
}

// Parse a single chain element of `fallback: [...]`: any selector, plus
// `point`.
//
// The same parser as every selector (a hand-kept subset once left
// `label`, `role` and modifiers out of chains); the chain adds `point`,
// a form that only makes sense as a last resort.
pub(crate) fn parse_fallback_element(v: &Value, field: &str) -> Result<Selector, ParseError> {
    let map = match v {
        Value::Mapping(m) => m,
        // A bare string is `text` everywhere else, but with
        // `SMIX_AUTO_OCR_FALLBACK=1` the main parser lifts it into a chain
        // of its own, and a chain inside a chain is refused below.
        other => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!("fallback chain element expected a map, got {other:?}"),
            });
        }
    };
    if let Some(p) = map.get(Value::String("point".into())) {
        let (nx, ny) = match p {
            Value::String(s) => parse_point(s)?,
            Value::Sequence(seq) if seq.len() == 2 => {
                let nx = seq[0].as_f64().ok_or_else(|| ParseError::InvalidValue {
                    field: format!("{field}.point[0]"),
                    reason: "point[0] expected f64".into(),
                })?;
                let ny = seq[1].as_f64().ok_or_else(|| ParseError::InvalidValue {
                    field: format!("{field}.point[1]"),
                    reason: "point[1] expected f64".into(),
                })?;
                (nx, ny)
            }
            other => {
                return Err(ParseError::InvalidValue {
                    field: format!("{field}.point"),
                    reason: format!(
                        "point expected 'X%,Y%' string or [nx, ny] array, got {other:?}"
                    ),
                });
            }
        };
        return Ok(Selector::Point { nx, ny });
    }
    if map.contains_key(Value::String("fallback".into())) {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: "a chain inside a chain says nothing a flat chain does not; \
                     list its elements here instead"
                .into(),
        });
    }
    visible_to_selector(v).map_err(|e| match e {
        ParseError::InvalidValue { field: f, reason } => ParseError::InvalidValue {
            field: format!("{field}.{f}"),
            reason,
        },
        other => other,
    })
}

// `fallback: [...]`: each element any selector map, or `point`; an empty
// list has no chain to try.
pub(crate) fn parse_fallback_chain(v: &Value, field: &str) -> Result<Vec<Selector>, ParseError> {
    let seq = match v {
        Value::Sequence(s) => s,
        other => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!("fallback expected sequence, got {other:?}"),
            });
        }
    };
    if seq.is_empty() {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: "fallback chain must not be empty".into(),
        });
    }
    let mut chain = Vec::with_capacity(seq.len());
    for (i, elem) in seq.iter().enumerate() {
        chain.push(parse_fallback_element(elem, &format!("{field}[{i}]"))?);
    }
    Ok(chain)
}

// `anchored: { anchor: <selector>, dx: <f>, dy: <f> }`: dx/dy are shares
// of the viewport, negative for left / up.
pub(crate) fn parse_anchored(v: &Value, field: &str) -> Result<(Selector, f64, f64), ParseError> {
    let map = match v {
        Value::Mapping(m) => m,
        other => {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: format!("anchored expected map, got {other:?}"),
            });
        }
    };
    only_keys(map, field, &["anchor", "dx", "dy"])?;
    let anchor_raw =
        map.get(Value::String("anchor".into()))
            .ok_or_else(|| ParseError::InvalidValue {
                field: format!("{field}.anchor"),
                reason: "anchored.anchor required".into(),
            })?;
    let anchor = visible_to_selector(anchor_raw)?;
    let dx = map
        .get(Value::String("dx".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::InvalidValue {
            field: format!("{field}.dx"),
            reason: "anchored.dx required (f64)".into(),
        })?;
    let dy = map
        .get(Value::String("dy".into()))
        .and_then(Value::as_f64)
        .ok_or_else(|| ParseError::InvalidValue {
            field: format!("{field}.dy"),
            reason: "anchored.dy required (f64)".into(),
        })?;
    Ok((anchor, dx, dy))
}

// `ocrText: "Submit"` with `locales:` beside it, or the full form
// `ocrText: { text: "送信", locales: ["ja"] }`. No locales is an empty
// list, which the adapter fills from the device's.
pub(crate) fn parse_ocr_text(
    v: &Value,
    beside: &serde_norway::Mapping,
    field: &str,
) -> Result<(String, Vec<String>), ParseError> {
    let bad = |field: String, reason: String| ParseError::InvalidValue { field, reason };
    let outer = beside.get(Value::String("locales".into()));
    let (text, locales) = match v {
        Value::String(s) if s.is_empty() => {
            return Err(bad(field.into(), "ocrText must be non-empty".into()));
        }
        Value::String(s) => (s.as_str(), outer),
        Value::Mapping(m) => {
            only_keys(m, field, &["text", "locales"])?;
            let inner = m.get(Value::String("locales".into()));
            if inner.is_some() && outer.is_some() {
                let twice = "`locales` is given inside `ocrText` and beside it; keep one";
                return Err(bad(format!("{field}.locales"), twice.into()));
            }
            let text = m.get(Value::String("text".into())).and_then(Value::as_str);
            match text {
                Some(t) if !t.is_empty() => (t, inner.or(outer)),
                Some(_) => {
                    let empty = "ocrText.text must be non-empty";
                    return Err(bad(format!("{field}.text"), empty.into()));
                }
                None => {
                    let missing = "ocrText.text must be string";
                    return Err(bad(format!("{field}.text"), missing.into()));
                }
            }
        }
        other => {
            let got = format!("ocrText expected string or map, got {other:?}");
            return Err(bad(field.into(), got));
        }
    };
    let codes = |l: &Value| -> Option<Vec<String>> {
        let seq = l.as_sequence()?;
        seq.iter().map(|c| c.as_str().map(String::from)).collect()
    };
    let locales = match locales {
        None => Vec::new(),
        Some(l) => codes(l).ok_or_else(|| {
            let want = format!("expected a list of language codes, got {l:?}");
            bad(format!("{field}.locales"), want)
        })?,
    };
    Ok((text.to_string(), locales))
}

// Parse `{ en: "...", ja: "...", es: "..." }` per-locale text
// table into a BTreeMap<String, String>. Keys must be non-empty strings;
// values must be non-empty strings; empty table → InvalidValue.
pub(crate) fn parse_localized_table(
    map: &serde_norway::Mapping,
    field: &str,
) -> Result<BTreeMap<String, String>, ParseError> {
    let mut table = BTreeMap::new();
    for (k, v) in map {
        let key = k.as_str().ok_or_else(|| ParseError::InvalidValue {
            field: field.into(),
            reason: format!("locale key must be string, got {:?}", k),
        })?;
        let value = v.as_str().ok_or_else(|| ParseError::InvalidValue {
            field: format!("{field}.{key}"),
            reason: format!("locale value must be string, got {:?}", v),
        })?;
        if key.is_empty() || value.is_empty() {
            return Err(ParseError::InvalidValue {
                field: field.into(),
                reason: "locale key + value both must be non-empty".into(),
            });
        }
        table.insert(key.to_string(), value.to_string());
    }
    if table.is_empty() {
        return Err(ParseError::InvalidValue {
            field: field.into(),
            reason: "localized_text table must not be empty".into(),
        });
    }
    Ok(table)
}

/// Read a `text:` value as a pattern.
///
/// Two forms. A plain string goes through [`text_to_pattern`], which
/// promotes it to a regex only when it contains `|`. A mapping
/// `{regex, flags}` — the shape `smix_selector::Pattern` has always
/// serialized to — says so explicitly.
///
/// The mapping is how a regex is asked for on purpose: widening the
/// detection would turn `Delete?` and `3.5` into patterns, silently.
///
/// `None` means the key is absent or not one of the two forms, which
/// leaves the caller's other selector arms to try.
pub(crate) fn text_pattern_from(raw: &Value, field: &str) -> Option<Result<Pattern, ParseError>> {
    match raw {
        Value::String(s) => Some(Ok(text_to_pattern(s))),
        Value::Mapping(m) => {
            let regex = m.get(Value::String("regex".into()))?;
            if let Err(e) = only_keys(m, field, &["regex", "flags"]) {
                return Some(Err(e));
            }
            let Some(regex) = regex.as_str() else {
                return Some(Err(ParseError::InvalidValue {
                    field: format!("{field}.regex"),
                    reason: "regex must be a string".into(),
                }));
            };
            let flags = m
                .get(Value::String("flags".into()))
                .and_then(Value::as_str)
                .unwrap_or("i")
                .to_string();
            Some(Ok(Pattern::Regex {
                regex: regex.to_string(),
                flags,
            }))
        }
        _ => None,
    }
}

/// Infer a [`Pattern`] from a text body. Maestro treats `|` as regex
/// alternation (mirrors maestro Kotlin `TestRunner.kt` / `XPathSelector.kt`
/// `Regex(text)` semantics); plain bodies stay as case-insensitive
/// literals. Empty bodies stay as empty [`Pattern::Text`] for explicit
/// downstream rejection.
#[must_use]
pub fn text_to_pattern(s: &str) -> Pattern {
    if s.contains('|') {
        Pattern::Regex {
            regex: s.to_string(),
            flags: "i".to_string(),
        }
    } else {
        Pattern::Text(s.to_string())
    }
}
