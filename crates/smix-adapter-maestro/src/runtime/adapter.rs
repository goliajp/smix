//! Building an adapter, and the state it keeps between steps: templates, effects, secrets.

use super::*;

impl<'a, A: AppLike + ?Sized> Adapter<'a, A> {
    /// The matched element's box in device-independent pixels.
    ///
    /// Waits for the element the way the other element verbs do. Which
    /// box: the one the element occupies, not the part that shows — the
    /// question is whether the layout moved, and scrolling a row half out
    /// of view changes what shows without moving anything.
    pub(crate) async fn bounds_in_points(
        &self,
        selector: &Selector,
    ) -> Result<smix_sdk::Rect, RunError> {
        let (_, bounds) = self
            .wait_for_bounds(selector, "no element to measure")
            .await?;
        let ppp = self.app.pixels_per_point().await?;
        Ok(smix_sdk::rect_in_points(bounds, ppp))
    }

    /// Construct a dispatcher bound to `app` and `base_dir`.
    pub fn new(app: &'a A, base_dir: PathBuf) -> Self {
        Self {
            app,
            base_dir,
            last_bundle: None,
            run_stack: Vec::new(),
            output: std::collections::BTreeMap::new(),
            remembered_bounds: std::collections::BTreeMap::new(),
            secrets: Vec::new(),
            typing_warnings: Default::default(),
            environment: Default::default(),
            env: std::collections::BTreeMap::new(),
            debug_output: None,
            debug_records: Vec::new(),
            timing: vec![Vec::new()],
            step_index: 0,
            running_step: 0,
            failed_after_the_steps: false,
            read_failed: None,
            last_locale: "en".to_string(),
            metro_tail: None,
            step_ms_cursors: vec![0],
            fixture_registry: None,
            launch_activity: None,
            apps: None,
            no_fail_annotate: false,
            ai_cfg: smix_ai_tier::AiTierConfig::default(),
            quiescence: smix_sdk::quiescence::QuiescenceParams::default(),
            warn: std::sync::Arc::new(|w| eprintln!("WARN: {w}")),
            chains_walked: Vec::new(),
            chain_bound: smix_driver::chain::usual(),
        }
    }

    /// How long a `fallback:` chain is walked. For tests; a run uses the
    /// usual bound.
    #[doc(hidden)]
    pub fn with_chain_bound(mut self, bound: Duration) -> Self {
        self.chain_bound = bound;
        self
    }

    /// How each `fallback:` chain the run walked ended, with the number of
    /// the step that walked it, in the order walked: a hit, a miss and a
    /// chain a layer's failure ended alike.
    pub fn chains_walked(&self) -> &[(usize, smix_driver::chain::Ended)] {
        &self.chains_walked
    }

    /// Send each step's warnings to `warn` as the step ends.
    pub fn with_warn(mut self, warn: impl Fn(&str) + Send + Sync + 'static) -> Self {
        self.warn = std::sync::Arc::new(warn);
        self
    }

    /// Accumulated per-step trace records populated when
    /// `--debug-output` is set. Available after `run()` returns
    /// regardless of Ok/Err, so a failed run's partial trace is still
    /// consumable by the CLI summary writer.
    pub fn debug_records(&self) -> &[StepDebugRecord] {
        &self.debug_records
    }

    /// The step a run stopped in, as the `STEP n` lines count them: the
    /// last one begun. `None` before the first, and for a run that failed
    /// after its last step had passed.
    pub fn stopped_in_step(&self) -> Option<usize> {
        (self.step_index > 0 && !self.failed_after_the_steps).then_some(self.step_index)
    }

    /// The time each of the flow's steps took, with the steps each ran
    /// under it. Kept for every run, and after a failed one up to the
    /// step that failed.
    pub fn step_timings(&self) -> &[crate::StepTiming] {
        self.timing.first().map_or(&[], Vec::as_slice)
    }

    /// Run `step`, recording its time and the phases the driver marked
    /// under the step running it.
    pub(crate) async fn timed_step(
        &mut self,
        index: Option<usize>,
        step: &Step,
        warnings: &mut Vec<String>,
    ) -> (Result<RunStepReport, RunError>, u64) {
        self.timing.push(Vec::new());
        self.read_failed = None;
        let started = std::time::Instant::now();
        let (result, phases) = smix_driver::phases::record(self.run_step(step, warnings)).await;
        let result = match result {
            Err(RunError::Sdk(e)) => Err(RunError::Sdk(self.without_secrets(e))),
            other => other,
        };
        let failed = self.read_failed.take().filter(|_| result.is_err());
        let wall_ms = started.elapsed().as_millis() as u64;
        let steps = self.timing.pop().expect("pushed above");
        let summary = crate::entry::summarize_step(step);
        let timing = crate::StepTiming::of(index, summary, &result, failed, wall_ms, phases, steps);
        self.timing
            .last_mut()
            .expect("the flow's own level is never popped")
            .push(timing);
        (result, wall_ms)
    }

    /// Point the AI-assertion verbs at a specific judge.
    #[must_use]
    pub fn with_ai_config(mut self, cfg: smix_ai_tier::AiTierConfig) -> Self {
        self.ai_cfg = cfg;
        self
    }

    /// Override what counts as a still screen for `waitForAnimationToEnd`.
    #[must_use]
    pub fn with_quiescence(mut self, params: smix_sdk::quiescence::QuiescenceParams) -> Self {
        self.quiescence = params;
        self
    }

    /// Opt-out for auto-annotate on --debug-output
    /// fail-PNG. Consumer sets via `smix run --no-fail-annotate`.
    #[must_use]
    pub fn with_no_fail_annotate(mut self, no_annotate: bool) -> Self {
        self.no_fail_annotate = no_annotate;
        self
    }

    /// Attach a [`smix_metro_log::MetroLogTail`] for
    /// signal-await verbs. Idempotent: subsequent calls replace the
    /// tail (subscriber lifecycle is caller's responsibility).
    #[must_use]
    pub fn with_metro_tail(mut self, tail: smix_metro_log::MetroLogTail) -> Self {
        self.metro_tail = Some(tail);
        self
    }

    /// Attach a fixture registry for the
    /// [`Step::Fixture`] verb.
    #[must_use]
    pub fn with_fixture_registry(mut self, reg: smix_fixture::FixtureRegistry) -> Self {
        self.fixture_registry = Some(reg);
        self
    }

    /// Resolve the `app:` of subflow files read at run time with the
    /// config the top-level flow was resolved with.
    #[must_use]
    pub fn with_apps(mut self, apps: crate::AppsConfig, platform: smix_driver::Platform) -> Self {
        self.apps = Some((apps, platform));
        self
    }

    /// Seed the env store used by `${NAME}` env lookup. Builder-style.
    /// The preferred entry point is `run_flow` in `entry.rs`, which
    /// wires `FlowArgs.env_vars` through.
    pub fn with_env(mut self, env: std::collections::BTreeMap<String, String>) -> Self {
        self.env = env;
        self
    }

    /// Enable per-step debug artifacts under `dir`. `run_steps` will
    /// write `<dir>/step-<N>-<verb>.json` + (on fail)
    /// `<dir>/step-<N>-fail.png`. Builder-style. `dir` is created if it
    /// doesn't exist on first write.
    pub fn with_debug_output(mut self, dir: PathBuf) -> Self {
        self.debug_output = Some(dir);
        self
    }

    /// Extract `(xx)` from `-AppleLanguages "(xx)"` pattern in a
    /// `launchApp.arguments` array. Returns Some("xx") on match; None when
    /// arg pair missing or shape mismatches. Used by [`Adapter::run_step`]
    /// to update `last_locale` for [`Selector::LocalizedText`] desugar.
    pub(crate) fn extract_apple_languages(args: &[String]) -> Option<String> {
        let mut iter = args.iter();
        while let Some(a) = iter.next() {
            if a == "-AppleLanguages"
                && let Some(v) = iter.next()
            {
                // v has shape "(en)" / "(ja)" / etc; strip parens
                let trimmed = v
                    .trim()
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .trim();
                if !trimmed.is_empty() {
                    // BCP-47 codes can be "en" / "en-US"; we use just
                    // the language subtag for table lookup.
                    let lang = trimmed.split(&['-', '_'][..]).next().unwrap_or(trimmed);
                    return Some(lang.to_string());
                }
            }
        }
        None
    }

    /// Seed the yaml flow-level `output` store. Builder-style;
    /// useful for tests that exercise `${output.x}` expansion / assertTrue.
    pub fn with_output(
        mut self,
        output: std::collections::BTreeMap<String, crate::ExprValue>,
    ) -> Self {
        self.output = output;
        self
    }

    /// `thresholdPercentage` as a share, after its `${…}` are expanded —
    /// a value maestro reads as a string for the same reason.
    pub(crate) fn match_percent(&self, raw: &str) -> Result<f64, RunError> {
        let expanded = self.expand_template(raw)?;
        match expanded.trim().parse::<f64>() {
            Ok(n) if (0.0..=100.0).contains(&n) => Ok(n),
            _ => Err(RunError::Parse(ParseError::InvalidValue {
                field: "assertScreenshot.thresholdPercentage".into(),
                reason: format!(
                    "{expanded:?} is not a share of pixels from 0 to 100{}",
                    if expanded == raw {
                        String::new()
                    } else {
                        format!(" (written as {raw:?})")
                    }
                ),
            })),
        }
    }

    /// Expand `${expr}` placeholders inside `src`. Non-`${...}`
    /// segments preserved verbatim. Engine errors surface as
    /// `RunError::Sdk(DriverError)` (AI-readable hint).
    pub(crate) fn expand_template(&self, src: &str) -> Result<String, RunError> {
        let mut out = String::new();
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
                let ctx = crate::ExprContext {
                    output: self.output.clone(),
                    env: self.env.clone(),
                };
                let value = crate::expr_eval(inner, &ctx).map_err(|e| {
                    RunError::Sdk(ExpectationFailure::new(FailureInit {
                        code: Some(FailureCode::DriverError),
                        message: format!("expression error in template `${{{inner}}}`: {e}"),
                        suggestions: vec![format!("{e}")],
                        ..FailureInit::caused_by(smix_sdk::Cause::Flow)
                    }))
                })?;
                out.push_str(&value.to_template_string());
                i = j + 1;
            } else {
                let rest = &src[i..];
                let end = rest.find("${").unwrap_or(rest.len());
                out.push_str(&rest[..end]);
                i += end;
            }
        }
        Ok(out)
    }

    /// Whether `selector`'s element may be touched by a tap that does not
    /// look for itself: nothing covers it (the runner does not report it
    /// unhittable) and it stands where it stood a moment ago. A sheet
    /// sliding in moves its buttons, and a tap computed from one frame
    /// lands where the button was. Absent or unreadable say nothing here:
    /// the tap that follows answers for those.
    pub(crate) async fn ready_to_touch(&self, selector: &Selector) -> bool {
        let read = |tree: smix_sdk::A11yNode| {
            smix_selector_resolver::resolve_selector(&tree, selector)
                .map(|n| (n.hittable != Some(false), n.bounds))
        };
        let Ok(first) = self.app.tree().await.map(read) else {
            return true;
        };
        let Some((reachable, at)) = first else {
            return true;
        };
        if !reachable {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        match self.app.tree().await.map(read) {
            Ok(Some((true, again))) => again == at,
            Ok(Some((false, _))) => false,
            _ => true,
        }
    }

    /// Do `action`, wait `within_ms` for `until` to show (or go); while it
    /// has not and the target still stands where it stood, do it again, at
    /// most `retries` more times. Once the target has moved or left, the
    /// action landed, so each retry left is spent waiting another
    /// `within_ms` instead. See [`crate::until_effect`].
    pub(crate) async fn run_until_effect(
        &mut self,
        action: &Step,
        until: &Selector,
        until_visible: bool,
        within_ms: u64,
        retries: u32,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let verb = summarize_step_verb(action);
        let target = crate::until_effect::target_of(action);
        let within = Duration::from_millis(within_ms);
        let mut times = 0;
        let mut windows = 0;
        let mut moved = false;
        let mut unread: Option<String>;
        let mut before = self.anchor_of(&target).await;
        loop {
            if !moved {
                let report = Box::pin(self.run_step(action, warnings)).await?;
                if !matches!(report, RunStepReport::Ok) {
                    // an optional action that found nothing to act on
                    return Ok(report);
                }
                times += 1;
            }
            windows += 1;
            match self.effect_shows(until, until_visible, within).await {
                Ok(true) => return Ok(RunStepReport::Ok),
                Ok(false) => unread = None,
                Err(said) => unread = Some(said),
            }
            if !moved {
                let now = self.anchor_of(&target).await;
                moved = before.is_none() || now != before;
                before = now;
            }
            if windows > retries {
                break;
            }
            warnings.push(if moved {
                format!(
                    "{verb}: the effect did not show within {within_ms} ms, and the target moved \
                     or left, so the action landed; waiting another {within_ms} ms without doing \
                     it again ({windows} of {retries})"
                )
            } else {
                format!(
                    "{verb}: the effect did not show within {within_ms} ms and the target is \
                     where it was; doing it again ({windows} of {retries})"
                )
            });
        }
        let err = crate::until_effect::not_seen(
            &verb,
            until,
            until_visible,
            within_ms * u64::from(windows),
            times,
            moved,
            unread.as_deref(),
        );
        let hint = self.capture_timeout_dump(&verb).await;
        let err = match self.app.tree().await {
            Ok(tree) => {
                let mut e = err;
                e.visible_elements = smix_sdk::screen_facts(&tree, 10).elements;
                e
            }
            Err(_) => err,
        };
        Err(annotate_timeout_error(RunError::Sdk(err), hint))
    }

    /// Where `target` stands now: its id and box, or `None` when it is not
    /// on screen.
    pub(crate) async fn anchor_of(&self, target: &Selector) -> Option<crate::until_effect::Anchor> {
        let tree = self.app.tree().await.ok()?;
        let n = smix_selector_resolver::resolve_selector(&tree, target)?;
        Some(crate::until_effect::Anchor {
            id: n.identifier.clone(),
            bounds: n.bounds,
        })
    }

    /// Whether `until` shows (or is gone) within `within`: `Err` with the
    /// sentence when a wait for it to go ended on a screen not read.
    pub(crate) async fn effect_shows(
        &self,
        until: &Selector,
        visible: bool,
        within: Duration,
    ) -> Result<bool, String> {
        if visible {
            return Ok(self.app.wait_for(until, within).await.is_ok());
        }
        match self.app.absent(until, within).await {
            Err(e) if e.code == FailureCode::ScreenNotRead => Err(e.message),
            gone => Ok(gone.is_ok()),
        }
    }

    /// `e` with every secret this run has typed masked.
    pub(crate) fn without_secrets(&self, e: ExpectationFailure) -> ExpectationFailure {
        self.secrets.iter().fold(e, |e, s| e.without_secret(s))
    }

    /// A secret's value: `--env` first, then the process environment. The
    /// failure names the variable, never a value.
    pub(crate) fn secret_value(&self, name: &str) -> Result<String, RunError> {
        self.env
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                RunError::Sdk(ExpectationFailure::new(FailureInit {
                    code: Some(FailureCode::DriverError),
                    message: format!(
                        "inputText secret: the environment variable {name} is not set (or is \
                         empty); pass it with --env {name}=… or export it"
                    ),
                    ..FailureInit::caused_by(smix_sdk::Cause::Host)
                }))
            })
    }

    /// Eval a raw expression (no `${}` wrapping). Used by
    /// `assertTrue`. Errors → DriverError.
    pub(crate) fn eval_expr_or_driver(&self, src: &str) -> Result<crate::ExprValue, RunError> {
        let trimmed = src.trim();
        // Tolerate `${...}` wrapping: assertTrue: "${expr}" → strip it.
        let inner = if trimmed.starts_with("${") && trimmed.ends_with('}') {
            &trimmed[2..trimmed.len() - 1]
        } else {
            trimmed
        };
        let ctx = crate::ExprContext {
            output: self.output.clone(),
            env: self.env.clone(),
        };
        crate::expr_eval(inner, &ctx).map_err(|e| {
            RunError::Sdk(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!("expression error in `{src}`: {e}"),
                suggestions: vec![format!("{e}")],
                ..FailureInit::caused_by(smix_sdk::Cause::Flow)
            }))
        })
    }
}
