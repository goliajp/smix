//! Repeat, retry, conditions, scripts and subflows.

use crate::runtime::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// One loop for both halves, because maestro has one.
    ///
    /// `while (checkCondition() && counter < maxRuns)`: a condition that
    /// is not there holds, a count that is not there is unbounded, and
    /// with both present BOTH must allow the next pass. smix used to
    /// pick one at parse time and had no way to express the pair.
    ///
    /// `MAX_REPEAT_ITERATIONS` still bounds a count-less loop: a
    /// condition that never goes false is a flow that never ends, and
    /// the message says which condition and what to do about it.
    pub(crate) async fn run_repeat(
        &mut self,
        times: Option<u32>,
        while_: Option<&FlowCondition>,
        while_expr: Option<&str>,
        commands: &[Step],
        warnings: &mut Vec<String>,
    ) -> Result<(), RunError> {
        let mut iter = 0u32;
        loop {
            if let Some(n) = times
                && iter >= n
            {
                break;
            }
            // Asked before each pass, the count included — maestro
            // checks the condition first and so does this.
            let checked = match (while_, while_expr) {
                (Some(c), _) => {
                    let (holds, said, never_set) =
                        self.evaluate_condition(c, "repeat.while", warnings).await?;
                    if !holds {
                        break;
                    }
                    Some((said, never_set))
                }
                (None, Some(expr)) => {
                    let evaluated = self.eval_expression(expr, "repeat.while", warnings)?;
                    if !evaluated.read.is_truthy() {
                        break;
                    }
                    Some((format!("`{expr}`"), evaluated.never_set()))
                }
                (None, None) => None,
            };
            Box::pin(self.run_steps_inner(commands, warnings)).await?;
            iter += 1;
            // Only an unbounded loop can run away; a count is its own
            // bound and a flow asking for more than this many passes
            // has said so.
            if times.is_none() && iter >= MAX_REPEAT_ITERATIONS {
                let (said, never_set) =
                    checked.unwrap_or_else(|| ("(no condition)".into(), Vec::new()));
                let never_set = expressions::never_set_words(&never_set);
                return Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "repeat.while: max iterations ({MAX_REPEAT_ITERATIONS}) exceeded — the condition still held after the last pass ({said}{never_set}); the body has to change what it checks"
                    ),
                    suggestions: vec![
                        "Add `times: N` to bound it, or make the body change what the condition checks".to_string(),
                    ],
                    ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                })));
            }
        }
        Ok(())
    }

    /// Scope a block's `env` over the caller's: every value is expanded
    /// against the caller's scope first (so `B: ${A}` in the same block
    /// reads the caller's `A`), then the names are laid over it. Returns
    /// the caller's scope for [`Self::leave_env`], or `None` when the
    /// block declares nothing.
    pub(crate) fn enter_env(
        &mut self,
        env: &[(String, String)],
        warnings: &mut Vec<String>,
    ) -> Result<Option<std::collections::BTreeMap<String, String>>, RunError> {
        if env.is_empty() {
            return Ok(None);
        }
        let expanded = env
            .iter()
            .map(|(k, v)| {
                let at = format!("runFlow.env.{k}");
                Ok((k.clone(), self.expand_template(v, &at, warnings)?))
            })
            .collect::<Result<Vec<_>, RunError>>()?;
        let outer = self.env.clone();
        self.env.extend(expanded);
        Ok(Some(outer))
    }

    pub(crate) fn leave_env(&mut self, outer: Option<std::collections::BTreeMap<String, String>>) {
        if let Some(outer) = outer {
            self.env = outer;
        }
    }

    pub(crate) async fn evaluate_optional_condition(
        &mut self,
        when: Option<&FlowCondition>,
        warnings: &mut Vec<String>,
    ) -> Result<(bool, String), RunError> {
        match when {
            Some(c) => {
                let (holds, reason, _) =
                    self.evaluate_condition(c, "runFlow.when", warnings).await?;
                Ok((holds, reason))
            }
            None => Ok((true, "unconditional".to_string())),
        }
    }

    /// Whether a condition holds, a reason naming every part that was
    /// checked, and the names never set that it met. The reason leaves those
    /// out: a block repeats it for every skip, and their note is given once.
    /// `at` is the key the condition stands under.
    ///
    /// maestro's order (`Orchestra.evaluateCondition`): platform, `true`,
    /// visible, notVisible; the first that fails decides, so a block for
    /// the other platform never looks at the screen.
    ///
    /// `visible` and `notVisible` look once through [`Self::absent_now`]: a
    /// look that read the screen and found no match reads as "not
    /// visible"; a screen without the app is looked at again for up to
    /// three seconds and then fails the step `SCREEN_NOT_READ`, and any
    /// other driver error fails it at once, as a broken `true:`
    /// expression does.
    pub(crate) async fn evaluate_condition(
        &mut self,
        c: &FlowCondition,
        at: &str,
        warnings: &mut Vec<String>,
    ) -> Result<(bool, String, Vec<String>), RunError> {
        let mut parts: Vec<String> = Vec::new();
        let mut never_set = Vec::new();
        let holds = 'check: {
            if let Some(p) = c.platform {
                let device = self.app.platform();
                let ok = p.matches(device);
                parts.push(format!(
                    "when.platform={} (device is {})",
                    p.name(),
                    crate::ConditionPlatform::name_of(device)
                ));
                if !ok {
                    break 'check false;
                }
            }
            if let Some(script) = &c.script {
                let (expanded, names) =
                    self.expand_condition(script, &format!("{at}.true"), warnings)?;
                never_set = names;
                let ok = script_condition_holds(&expanded);
                parts.push(format!("when.true=`{script}` → `{expanded}` ({ok})"));
                if !ok {
                    break 'check false;
                }
            }
            if let Some(sel) = &c.visible {
                let visible = !self.absent_now(sel).await?;
                parts.push(format!(
                    "when.visible={visible} ({})",
                    smix_sdk::describe_selector(sel)
                ));
                if !visible {
                    break 'check false;
                }
            }
            if let Some(sel) = &c.not_visible {
                let visible = !self.absent_now(sel).await?;
                parts.push(format!(
                    "when.notVisible visible={visible} ({})",
                    smix_sdk::describe_selector(sel)
                ));
                if visible {
                    break 'check false;
                }
            }
            true
        };
        let checked = parts.join("; ");
        let reason = match &c.label {
            Some(label) => format!("`{label}` ({checked})"),
            None => checked,
        };
        Ok((holds, reason, never_set))
    }

    pub(crate) async fn expand_subflow(
        &mut self,
        rel: &str,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        // The `std/<name>.yaml` prefix resolves to the
        // shipped std-subflow catalogue. Priority:
        //   1. <cwd>/std/<name>.yaml (consumer override)
        //   2. <SMIX_STD_SUBFLOWS>/<name>.yaml (env override)
        //   3. ~/.local/share/smix/std/<name>.yaml (install shipped)
        //   4. <crate>/std/<name>.yaml (source tree, dev)
        let raw = if let Some(name) = rel.strip_prefix("std/") {
            resolve_std_subflow(name, &self.base_dir).ok_or_else(|| {
                RunError::Io(format!(
                    "std subflow `{name}` not found in cwd/std/, $SMIX_STD_SUBFLOWS, ~/.local/share/smix/std/, or source tree"
                ))
            })?
        } else {
            self.base_dir.join(rel)
        };
        let abs = match raw.canonicalize() {
            Ok(p) => p,
            Err(e) => {
                return Err(RunError::Io(format!("canonicalize {}: {e}", raw.display())));
            }
        };

        if self.run_stack.contains(&abs) {
            return Err(RunError::RunFlowCycle(abs));
        }

        let mut parsed = match parse_flow_file(&abs) {
            Ok(f) => f,
            Err(ParseError::UnsupportedCommand(cmd)) => {
                let reason = format!(
                    "subflow {} contains unsupported command `{}`; skipped (§9 #5)",
                    abs.display(),
                    cmd
                );
                warnings.push(reason.clone());
                return Ok(RunStepReport::skipped(reason));
            }
            Err(other) => return Err(RunError::Parse(other)),
        };
        if let Some((apps, platform)) = &self.apps {
            crate::resolve_app_into_flow(&mut parsed, apps, *platform)
                .map_err(|e| RunError::Io(format!("subflow {}: {e}", abs.display())))?;
        }

        let new_base = abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.base_dir.clone());
        let saved_base = std::mem::replace(&mut self.base_dir, new_base);
        self.run_stack.push(abs.clone());

        // Box::pin breaks the async recursion cycle (expand_subflow → run_steps
        // → run_step → expand_subflow) — without it the future type would be
        // infinitely sized.
        let result = Box::pin(self.run_steps(&parsed.steps)).await;

        self.run_stack.pop();
        self.base_dir = saved_base;

        let inner = result?;
        Ok(RunStepReport::ExpandedSubflow {
            path: abs,
            inner: Box::new(inner),
        })
    }

    pub(crate) async fn run_control_step(
        &mut self,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        match step {
            Step::Optional(inner) => {
                // the skip names what was checked, which the failure may not carry
                let ran = Box::pin(self.run_step(inner, warnings))
                    .await
                    .map_err(|e| match e {
                        RunError::Sdk(mut f) if f.selector.is_none() => {
                            f.selector = crate::selector_support::slot_selectors(inner)
                                .first()
                                .map(|(_, sel)| (*sel).clone());
                            RunError::Sdk(f)
                        }
                        other => other,
                    });
                let opts = crate::BlockOptions {
                    optional: true,
                    ..Default::default()
                };
                block_outcome(&summarize_step_verb(inner), &opts, ran)
            }
            Step::UntilEffect(crate::UntilEffectArgs {
                action,
                until,
                until_visible,
                within_ms,
                retries,
            }) => {
                let until = self.desugar_localized_text(until).into_owned();
                self.run_until_effect(
                    action,
                    &until,
                    *until_visible,
                    *within_ms,
                    *retries,
                    warnings,
                )
                .await
            }
            Step::Repeat(crate::RepeatArgs {
                times,
                while_,
                while_expr,
                commands,
                opts,
            }) => {
                let result = Box::pin(self.run_repeat(
                    *times,
                    while_.as_deref(),
                    while_expr.as_deref(),
                    commands,
                    warnings,
                ))
                .await;
                block_outcome("repeat", opts, result.map(|()| RunStepReport::Ok))
            }
            Step::Retry(crate::RetryArgs {
                max_retries,
                commands,
            }) => {
                let mut last_err: Option<RunError> = None;
                for _ in 0..=*max_retries {
                    match Box::pin(self.run_steps_inner(commands, warnings)).await {
                        Ok(()) => return Ok(RunStepReport::Ok),
                        Err(e) => last_err = Some(e),
                    }
                }
                Err(last_err.expect("at least one attempt"))
            }
            Step::RunScript(crate::RunScriptArgs {
                source,
                when,
                env,
                opts,
            }) => {
                // The condition first: a `runScript` this device is not
                // meant to run is skipped, and skipping it must not
                // depend on whether the thing it would have done is
                // supported.
                if let Some(c) = when {
                    let (holds, checked, _) = self
                        .evaluate_condition(c, "runScript.when", warnings)
                        .await?;
                    if !holds {
                        return Ok(RunStepReport::skipped(format!(
                            "{}: {checked}",
                            opts.label.clone().unwrap_or_else(|| "runScript".into())
                        )));
                    }
                }
                // `env` is carried by the step and read by nothing yet:
                // there is no JS runtime for it to reach. Dropping it at
                // the parser instead would be the silent swallow C4
                // closed everywhere else, so it travels and waits.
                let _ = env;
                block_outcome("runScript", opts, Self::run_script_unsupported(source))
            }
            Step::EvalScript(crate::EvalScriptArgs { source }) => {
                Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "evalScript: a complete JS runtime is not supported. For boolean expressions, use `assertTrue: \"<expr>\"` with the minimal engine subset. source snippet: {:?}",
                        source.chars().take(80).collect::<String>()
                    ),
                    suggestions: vec![
                        "Use assertTrue + minimal expression engine for boolean checks".to_string(),
                    ],
                    ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                })))
            }
            Step::Fixture(crate::FixtureArgs { id, timeout_ms }) => {
                self.run_fixture(id, *timeout_ms).await
            }
            Step::RunFlow(rel) => self.expand_subflow(rel, warnings).await,
            Step::RunFlowInline(crate::RunFlowInlineArgs {
                when,
                steps,
                env,
                opts,
            }) => {
                // The condition goes through `evaluate_condition`, whose
                // visibility checks fire OCR when the selector contains
                // OcrText anywhere; a tree-only `App::find` would drop
                // those subs and skip the body with no signal under a
                // degraded a11y tree (RN Fabric on iOS 26.5).
                let when = when.as_ref();
                let (holds, gate) = self.evaluate_optional_condition(when, warnings).await?;
                if !holds {
                    let reason = format!(
                        "runFlow{} {gate}; skipped inline body ({} step{})",
                        label_suffix(opts),
                        steps.len(),
                        if steps.len() == 1 { "" } else { "s" }
                    );
                    return Ok(RunStepReport::skipped(reason));
                }
                let outer = self.enter_env(env, warnings)?;
                let result = Box::pin(self.run_steps_inner(steps, warnings)).await;
                self.leave_env(outer);
                block_outcome("runFlow", opts, result.map(|()| RunStepReport::Ok))
            }
            Step::RunFlowConditional(crate::RunFlowConditionalArgs {
                file,
                when,
                as_name,
                env,
                opts,
            }) => {
                let when = when.as_ref();
                let (holds, gate) = self.evaluate_optional_condition(when, warnings).await?;
                if !holds {
                    let reason = format!(
                        "runFlow{} {gate}; skipped subflow {file}",
                        label_suffix(opts)
                    );
                    return Ok(RunStepReport::skipped(reason));
                }
                let outer = self.enter_env(env, warnings)?;
                let result = self.expand_subflow(file, warnings).await;
                self.leave_env(outer);
                let result = block_outcome("runFlow", opts, result)?;
                // `as: <name>` outputs alias capture. After the
                // subflow runs (which conventionally ends with a
                // copyTextFrom that wrote to the device pasteboard), read
                // the clipboard and write it into the parent's outputs
                // map under the alias. Mirrors maestro `runFlow.as: name`
                // capture: caller can then reference ${output.name}.
                if let Some(name) = as_name {
                    match self.app.get_clipboard().await {
                        Ok(captured) => {
                            self.output
                                .insert(name.clone(), crate::ExprValue::String(captured));
                        }
                        Err(e) => {
                            warnings.push(format!(
                                "runFlow.as=`{name}`: clipboard read failed ({}); output[{name}] left unset",
                                e.message
                            ));
                        }
                    }
                }
                Ok(result)
            }
            _ => unreachable!("run_step routes only control steps here"),
        }
    }
}
