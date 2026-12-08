//! A flow file: its header, its step list, and the files it runs.

use super::*;

/// Parse a maestro YAML string into a [`Flow`].
///
/// The yaml must consist of (1) a top-level `appId: <bundle-id>` header,
/// (2) a `---` document separator, and (3) a sequence of single-key
/// mappings, one per command. Each command's value is dispatched to the
/// per-command parser; unknown commands surface as
/// [`ParseError::UnsupportedCommand`].
///
/// # Errors
///
/// See [`ParseError`].
pub fn parse_flow_yaml(yaml: &str) -> Result<Flow, ParseError> {
    // serde_norway::Deserializer::from_str yields each `---`-separated
    // document; the maestro convention is `header --- steps`.
    let mut docs = Vec::new();
    for doc in serde_norway::Deserializer::from_str(yaml) {
        let value = Value::deserialize(doc)?;
        docs.push(value);
    }
    if docs.is_empty() {
        return Err(ParseError::MissingField("appId".into()));
    }

    let (app_id, app) = extract_app_header(&docs[0])?;

    // Steps live in the document(s) after the header. If the header doc
    // already contains the steps (single-doc form), use those; otherwise
    // concatenate every following doc's sequence.
    let mut steps = Vec::new();
    for item in extract_steps_from_doc(&docs[0])? {
        steps.push(parse_step_item(item)?);
    }
    for doc in &docs[1..] {
        if let Some(seq) = doc.as_sequence() {
            for item in seq {
                steps.push(parse_step_item(item)?);
            }
        } else if !doc.is_null() {
            return Err(ParseError::InvalidValue {
                field: "<document>".into(),
                reason: "expected a sequence of step mappings".into(),
            });
        }
    }

    // Bare `- launchApp` steps inherit the flow header appId here
    // (parser layer; runtime stays appId-agnostic).
    crate::apps_config::fill_bare_launch_apps(&mut steps, &app_id);
    Ok(Flow {
        app_id,
        app,
        launch_activity: None,
        steps,
    })
}

/// Extract `(app_id, app)` from yaml header. Backward-compatible:
/// accepts legacy `appId:` literal, new `app:` logical key, or both. At
/// least one field key must be PRESENT (explicit empty `appId: ""` is
/// allowed for v5 tests probing the "no launch" boundary).
pub(crate) fn extract_app_header(doc: &Value) -> Result<(String, Option<String>), ParseError> {
    let map = doc.as_mapping().ok_or_else(|| ParseError::InvalidValue {
        field: "<header>".into(),
        reason: "expected a mapping with `appId` or `app`".into(),
    })?;
    let has_app_id = map.contains_key(Value::String("appId".into()));
    let has_app = map.contains_key(Value::String("app".into()));
    if !has_app_id && !has_app {
        return Err(ParseError::MissingField("app or appId".into()));
    }
    reject_unknown_keys(
        map,
        "<header>",
        "header",
        smix_verbs::HEADER_KEYS,
        smix_verbs::HEADER_REFUSED,
    )?;
    let app_id = map
        .get(Value::String("appId".into()))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_default();
    let app = map
        .get(Value::String("app".into()))
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok((app_id, app))
}

/// The steps a header carries under `steps:` (rare but valid); none when
/// the key is absent.
pub(crate) fn extract_steps_from_doc(doc: &Value) -> Result<&[Value], ParseError> {
    let steps = doc
        .as_mapping()
        .and_then(|m| m.get(Value::String("steps".into())));
    match steps {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Sequence(seq)) => Ok(seq),
        Some(other) => Err(ParseError::InvalidValue {
            field: "<header>.steps".into(),
            reason: format!("expected a sequence of steps, got {other:?}"),
        }),
    }
}

impl ParseError {
    /// True when the flow file itself is what is wrong — yaml that does not
    /// read, a key or value the parser refuses, a missing field, a verb smix
    /// does not have, a `runFlow` cycle. False when a file could not be read
    /// at all.
    pub fn flow_is_invalid(&self) -> bool {
        match self {
            ParseError::Io(_) => false,
            ParseError::Yaml(_)
            | ParseError::MissingField(_)
            | ParseError::InvalidValue { .. }
            | ParseError::UnsupportedCommand(_)
            | ParseError::RunFlowCycle { .. } => true,
        }
    }
}

/// Parse a maestro YAML file and recursively expand unconditional
/// `runFlow` references inline.
///
/// Conditional `runFlow: { when, file }` steps stay as
/// [`Step::RunFlowConditional`] leaves — the parser does not evaluate
/// `when.visible` (that is the runtime adapter's job in c3).
///
/// Cycle detection: a `Vec<PathBuf>` stack tracks the in-progress
/// canonicalized paths; re-entering a path returns
/// [`ParseError::RunFlowCycle`] with the full stack.
///
/// # Errors
///
/// See [`ParseError`].
pub fn parse_flow_file(path: &Path) -> Result<Flow, ParseError> {
    let mut stack: Vec<PathBuf> = Vec::new();
    parse_flow_file_inner(path, &mut stack)
}

pub(crate) fn parse_flow_file_inner(
    path: &Path,
    stack: &mut Vec<PathBuf>,
) -> Result<Flow, ParseError> {
    let abs = path
        .canonicalize()
        .map_err(|e| ParseError::Io(format!("canonicalize {}: {e}", path.display())))?;

    if stack.contains(&abs) {
        let mut stack_snapshot = stack.clone();
        stack_snapshot.push(abs.clone());
        return Err(ParseError::RunFlowCycle {
            path: abs,
            stack: stack_snapshot,
        });
    }

    stack.push(abs.clone());
    let result = parse_flow_file_body(&abs, stack);
    stack.pop();
    result
}

pub(crate) fn parse_flow_file_body(
    abs: &Path,
    stack: &mut Vec<PathBuf>,
) -> Result<Flow, ParseError> {
    let yaml = std::fs::read_to_string(abs)
        .map_err(|e| ParseError::Io(format!("read {}: {e}", abs.display())))?;
    let flow = parse_flow_yaml(&yaml)?;

    let dir = abs
        .parent()
        .ok_or_else(|| ParseError::Io(format!("{} has no parent directory", abs.display())))?;

    let mut expanded: Vec<Step> = Vec::with_capacity(flow.steps.len());
    for step in flow.steps {
        match step {
            Step::RunFlow(rel) => {
                let child = dir.join(&rel);
                let inner = parse_flow_file_inner(&child, stack)?;
                expanded.extend(inner.steps);
            }
            // `RunFlowConditional` paths are preserved (runtime evaluates
            // `when.visible` before deciding to expand). Rewrite the
            // relative path against THIS file's dir so the runtime can
            // resolve it regardless of which outer flow has expanded us
            // (`flow_a` runFlow-ing `flow_b` would otherwise leak its
            // own base dir into `flow_b`'s conditional paths).
            Step::RunFlowConditional(crate::RunFlowConditionalArgs {
                file,
                when,
                as_name,
                env,
                opts,
            }) => {
                let resolved = dir.join(&file);
                let resolved_str = resolved.to_string_lossy().to_string();
                expanded.push(Step::RunFlowConditional(crate::RunFlowConditionalArgs {
                    file: resolved_str,
                    when,
                    as_name,
                    env,
                    opts,
                }));
            }
            other => expanded.push(other),
        }
    }

    Ok(Flow {
        app_id: flow.app_id,
        app: flow.app,
        launch_activity: flow.launch_activity,
        steps: expanded,
    })
}
