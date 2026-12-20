//! `stays` and `extendedWaitUntil: { shown }`: a condition on one element,
//! read off the screen again and again.
//!
//! One reading is one question to the device: `AppLike::find` for
//! `visible` / `notVisible`, the same `assertVisible` and
//! `assertNotVisible` ask, and one tree for `shown`. There is no sleep
//! between the looks of a `stays`: the device's answer is the interval.

use std::time::{Duration, Instant};

use smix_driver::absence::{Look, Unread};
use smix_sdk::{ExpectationFailure, FailureCode, FailureInit};

use super::{Adapter, RunError, RunStepReport, annotate_timeout_error, summarize_step_verb};
use crate::watch::{Verdict, Watch};
use crate::{AppLike, Condition, Shown, Span};

/// One reading of the screen against a condition.
struct Reading {
    holds: bool,
    /// What was read, in words: "showed 0.56 of itself (…)".
    said: String,
}

fn rect(r: smix_sdk::Rect) -> String {
    format!("{:.0},{:.0} {:.0}×{:.0}", r.x, r.y, r.w, r.h)
}

async fn read_shown<A: AppLike + ?Sized>(
    app: &A,
    shown: &Shown,
) -> Result<Reading, ExpectationFailure> {
    let tree = app.tree().await?;
    let Some(node) = smix_selector_resolver::resolve_selector(&tree, &shown.selector) else {
        return Ok(Reading {
            holds: false,
            said: "was not on the screen at all".into(),
        });
    };
    let Some(f) = smix_sdk::shown_fraction(node, &tree) else {
        return Ok(Reading {
            holds: false,
            said: format!("has a frame with no area ({})", rect(node.bounds)),
        });
    };
    let part = node
        .visible_bounds
        .map_or_else(String::new, |v| format!("{} of ", rect(v)));
    Ok(Reading {
        holds: shown.bound.met_by(f),
        said: format!("showed {f:.2} of itself ({part}{})", rect(node.bounds)),
    })
}

/// One reading, or a `notVisible` look at a screen without the app.
async fn read<A: AppLike + ?Sized>(
    app: &A,
    condition: &Condition,
) -> Result<Result<Reading, Box<Unread>>, ExpectationFailure> {
    match condition {
        Condition::Visible(s) => Ok(Ok(Reading {
            holds: app.find(s).await?,
            said: "was not on screen".into(),
        })),
        Condition::NotVisible(s) => Ok(match app.look(s).await? {
            Look::Unread(u) => Err(u),
            look => Ok(Reading {
                holds: look != Look::Seen,
                said: "was on screen".into(),
            }),
        }),
        Condition::Shown(s) => read_shown(app, s).await.map(Ok),
    }
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// `extendedWaitUntil: { shown }`: read until the bound is met, or the
    /// time is up. `shown` arrives as written.
    pub(super) async fn wait_until_shown(
        &self,
        shown: &Shown,
        timeout: Duration,
    ) -> Result<RunStepReport, RunError> {
        let shown = Shown {
            selector: self.desugar_localized_text(&shown.selector).into_owned(),
            bound: shown.bound,
        };
        let what = smix_sdk::describe_selector(&shown.selector);
        let budget = smix_driver::poll::Budget::new(timeout);
        loop {
            let look = budget.look();
            let reading = read_shown(self.app, &shown).await.map_err(RunError::Sdk)?;
            if reading.holds {
                return Ok(RunStepReport::Ok);
            }
            if budget.spent_by(look) {
                let mut init = FailureInit {
                    code: Some(FailureCode::Timeout),
                    message: format!(
                        "extendedWaitUntil: {what} never showed {} of itself in {} ms; last it {}",
                        shown.bound.describe(),
                        timeout.as_millis(),
                        reading.said
                    ),
                    selector: Some(shown.selector.clone()),
                    ..FailureInit::caused_by(FailureCode::Timeout.usual_cause())
                };
                if let Ok(tree) = self.app.tree().await {
                    init = init.with_screen(smix_sdk::screen_facts(&tree, 10));
                }
                let err = RunError::Sdk(ExpectationFailure::new(init));
                let hint = self.capture_timeout_dump("extendedWaitUntil").await;
                return Err(annotate_timeout_error(err, hint));
            }
            tokio::time::sleep(budget.pause()).await;
        }
    }

    /// `stays`: watch the condition for its span, failing at the first
    /// reading that breaks it. The inner steps of a `during` run to their
    /// end whatever the watch sees, as `neverVisible`'s do: abandoning an
    /// action in flight leaves the device half way through it.
    pub(super) async fn run_stays(
        &mut self,
        condition: &Condition,
        span: &Span,
        warnings: &mut Vec<String>,
    ) -> Result<RunStepReport, RunError> {
        let condition = match condition {
            Condition::Visible(s) => {
                Condition::Visible(self.desugar_localized_text(s).into_owned())
            }
            Condition::NotVisible(s) => {
                Condition::NotVisible(self.desugar_localized_text(s).into_owned())
            }
            Condition::Shown(s) => Condition::Shown(Shown {
                selector: self.desugar_localized_text(&s.selector).into_owned(),
                bound: s.bound,
            }),
        };
        let began = Instant::now();
        let running = std::sync::Mutex::new((0_usize, String::new()));
        let finished = std::sync::atomic::AtomicBool::new(false);
        let asked = std::sync::atomic::AtomicU32::new(0);
        let attempts = std::sync::atomic::AtomicU32::new(0);
        let stopped = std::sync::atomic::AtomicBool::new(false);
        let app = self.app;
        let watch = async {
            let mut watch = Watch::default();
            let mut broke = None;
            let mut unread = None;
            loop {
                asked.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                let answer = read(app, &condition).await;
                let at = began.elapsed();
                match answer {
                    Ok(Err(u)) => {
                        watch.read_nothing();
                        unread = Some(u);
                    }
                    Ok(Ok(r)) => {
                        let (step, verb) = running.lock().expect("never poisoned").clone();
                        watch.looked(at, !r.holds, step, &verb);
                        if !r.holds {
                            broke = Some((r.said, app.tree().await.ok()));
                            break;
                        }
                    }
                    Err(e) => watch.could_not_look(e.message),
                }
                attempts.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                if finished.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
                tokio::task::yield_now().await;
            }
            stopped.store(true, std::sync::atomic::Ordering::Release);
            (watch, broke, unread)
        };
        let ((watch, broke, unread), inner) = match span {
            Span::For(ms) => {
                let timer = async {
                    tokio::time::sleep(Duration::from_millis(*ms)).await;
                    finished.store(true, std::sync::atomic::Ordering::Release);
                    Ok(())
                };
                tokio::join!(watch, timer)
            }
            Span::During(steps) => {
                let inner = async {
                    let mut outcome = Ok(());
                    for (i, step) in steps.iter().enumerate() {
                        *running.lock().expect("never poisoned") =
                            (i + 1, summarize_step_verb(step));
                        if let Err(e) = Box::pin(self.run_step(step, warnings)).await {
                            outcome = Err(e);
                            break;
                        }
                        // one look begun after each step before the next, so
                        // what a step left on the screen is read (see
                        // `run_never_visible`)
                        let asked_before = asked.load(std::sync::atomic::Ordering::Acquire);
                        while attempts.load(std::sync::atomic::Ordering::Acquire) <= asked_before
                            && !stopped.load(std::sync::atomic::Ordering::Acquire)
                        {
                            tokio::task::yield_now().await;
                        }
                    }
                    finished.store(true, std::sync::atomic::Ordering::Release);
                    outcome
                };
                tokio::join!(watch, inner)
            }
        };
        let span_took = began.elapsed();
        let what = smix_sdk::describe_selector(condition.selector());
        let verdict = watch.verdict(span_took);
        let over = match span {
            Span::For(ms) => format!("for {ms} ms"),
            Span::During(steps) => format!("during {} steps", steps.len()),
        };
        // an inner step's own failure is the one to report
        inner?;
        match verdict {
            Verdict::Seen(s) => {
                let (said, tree) = broke.expect("a break is recorded with its reading");
                let when = match span {
                    Span::During(_) if s.step == 0 => "before step 1 began".to_string(),
                    Span::During(steps) => {
                        format!(
                            "while step {} of {} ({}) was running",
                            s.step,
                            steps.len(),
                            s.verb
                        )
                    }
                    Span::For(_) => String::new(),
                };
                let mut init = FailureInit {
                    code: Some(FailureCode::AssertionFailed),
                    message: format!(
                        "stays {} {over}: {what} {said}, {} ms into the span{}{} — it had held at \
                         {} look{} before that",
                        condition.key(),
                        s.at.as_millis(),
                        if when.is_empty() { "" } else { ", " },
                        when,
                        s.looks_before,
                        if s.looks_before == 1 { "" } else { "s" },
                    ),
                    selector: Some(condition.selector().clone()),
                    ..FailureInit::caused_by(FailureCode::AssertionFailed.usual_cause())
                };
                if let Condition::Shown(sh) = &condition {
                    init.message.push_str(&format!(
                        " (it had to show {} of itself)",
                        sh.bound.describe()
                    ));
                }
                if let Some(tree) = tree {
                    init = init.with_screen(smix_sdk::screen_facts(&tree, 10));
                }
                Err(RunError::Sdk(ExpectationFailure::new(init)))
            }
            Verdict::NeverLooked {
                attempts,
                last_error,
            } => Err(RunError::Sdk(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: format!(
                    "stays {} {over}: none of its {attempts} attempts to read {what} came back \
                     (last: {last_error}), so nothing is known about the {} ms it spanned",
                    condition.key(),
                    span_took.as_millis()
                ),
                selector: Some(condition.selector().clone()),
                ..FailureInit::caused_by(smix_sdk::Cause::Unknown)
            }))),
            Verdict::NeverRead { unread: n } => {
                let u = unread.expect("an unread look is kept with its screen");
                let mut f = smix_driver::absence::not_read_failure(
                    condition.selector(),
                    &u,
                    n,
                    span_took.as_millis(),
                );
                f.message = format!(
                    "stays {} {over}: none of its looks read the app's screen: {}",
                    condition.key(),
                    f.message
                );
                f.unread_looks = Some(n);
                Err(RunError::Sdk(f))
            }
            Verdict::Clear {
                looks,
                failed,
                longest_gap,
                span,
                unread,
            } => {
                let failed = if failed == 0 {
                    String::new()
                } else {
                    format!(
                        " ({failed} more attempt{} did not come back)",
                        if failed == 1 { "" } else { "s" }
                    )
                };
                let failed = if unread == 0 {
                    failed
                } else {
                    format!(
                        "{failed} ({unread} more read a screen without the app and did not count)"
                    )
                };
                warnings.push(format!(
                    "stays {} {what}: held at {looks} looks over {} ms, longest gap {} ms{failed}",
                    condition.key(),
                    span.as_millis(),
                    longest_gap.as_millis()
                ));
                Ok(RunStepReport::Ok)
            }
        }
    }
}
