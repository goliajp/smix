use crate::{LogEntry, LogLevel, MetroLogTail};
use regex::Regex;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::time;

/// Window over which to look for a matching signal.
///
/// Three shapes cover the common use cases. The adapter runtime
/// translates `SinceStep(n)` to a specific `ms_since_start` cutoff
/// (captured at the moment step n's outcome was recorded), so the
/// runtime doesn't need step tracking here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// Everything since `MetroLogTail::start` (runner boot).
    SinceRun,
    /// After a specific `ms_since_start` cutoff. The adapter converts
    /// its `sinceStep: N` yaml field to this variant using the
    /// remembered cutoff for step N.
    SinceMs(u64),
    /// Trailing window: only entries whose `ms_since_start >= now - X`.
    LastMs(u64),
}

#[allow(clippy::derivable_impls)]
impl Default for Window {
    fn default() -> Self {
        Window::SinceRun
    }
}

/// Order semantics for [`MetroLogTail::await_signals`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalOrder {
    /// Every pattern must match at some point in the window; order
    /// doesn't matter.
    Any,
    /// Patterns must match in the exact listed sequence, no
    /// interleaving — `pattern[i+1]`'s first match must be at a
    /// higher `ms_since_start` than `pattern[i]`'s.
    Strict,
}

/// Compiled signal pattern.
#[derive(Clone, Debug)]
pub struct SignalMatcher {
    pub level: Option<LogLevel>,
    pub regex: Regex,
}

impl SignalMatcher {
    /// Compile a regex + optional level constraint.
    pub fn new(regex: &str, level: Option<LogLevel>) -> Result<Self, regex::Error> {
        Ok(Self {
            level,
            regex: Regex::new(regex)?,
        })
    }

    fn matches(&self, entry: &LogEntry) -> bool {
        if let Some(l) = self.level
            && entry.level != l
        {
            return false;
        }
        self.regex.is_match(&entry.message)
    }
}

#[derive(Debug, Error)]
pub enum AwaitError {
    #[error("signal {regex} not observed within {timeout_ms}ms (window={window:?})")]
    Timeout {
        regex: String,
        timeout_ms: u64,
        window: Window,
    },
    #[error(
        "signals ordering violated: pattern #{index} ({regex}) matched at ms_since_start={found_ms} before an earlier pattern's match at ms_since_start={prev_ms}"
    )]
    OrderViolation {
        index: usize,
        regex: String,
        found_ms: u64,
        prev_ms: u64,
    },
    #[error("regex compile: {0}")]
    Regex(#[from] regex::Error),
}

impl MetroLogTail {
    /// Await a single signal within `timeout`. Scans the ring buffer
    /// at 25 ms intervals; returns the first matching entry. Returns
    /// [`AwaitError::Timeout`] on budget exhaustion.
    pub async fn await_signal(
        &self,
        matcher: &SignalMatcher,
        timeout: Duration,
        window: Window,
    ) -> Result<LogEntry, AwaitError> {
        let deadline = Instant::now() + timeout;
        let mut interval = time::interval(Duration::from_millis(25));
        interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        loop {
            let began = Instant::now();
            if let Some(entry) = self.find_matching(matcher, window) {
                return Ok(entry);
            }
            if began >= deadline {
                return Err(AwaitError::Timeout {
                    regex: matcher.regex.as_str().to_string(),
                    timeout_ms: timeout.as_millis() as u64,
                    window,
                });
            }
            interval.tick().await;
        }
    }

    /// Await N signals — order semantics per [`SignalOrder`]. Returns
    /// the matching entries in the order of the input `matchers`
    /// (position `i` corresponds to `matchers[i]`).
    pub async fn await_signals(
        &self,
        matchers: &[SignalMatcher],
        order: SignalOrder,
        timeout: Duration,
        window: Window,
    ) -> Result<Vec<LogEntry>, AwaitError> {
        let deadline = Instant::now() + timeout;
        let mut interval = time::interval(Duration::from_millis(25));
        interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        loop {
            let began = Instant::now();
            if let Some(result) = self.try_match_all(matchers, order)? {
                return Ok(result);
            }
            if began >= deadline {
                // Report the first unmet matcher as the timeout regex.
                let idx = self.first_unmet(matchers, window);
                let regex = matchers[idx].regex.as_str().to_string();
                return Err(AwaitError::Timeout {
                    regex,
                    timeout_ms: timeout.as_millis() as u64,
                    window,
                });
            }
            interval.tick().await;
        }
    }

    /// Verify no unexpected log entries. Returns a Vec of violating
    /// entries — anything that (a) is level >= Warn and (b) doesn't
    /// match any allowlist pattern. Empty vec = clean.
    pub fn assert_clean(&self) -> Vec<LogEntry> {
        let buf = self.inner.buffer.read().expect("poisoned");
        let allow = self.inner.allowlist.read().expect("poisoned");
        buf.iter()
            .filter(|e| match e.level {
                LogLevel::Warn | LogLevel::Error => true,
                LogLevel::Log | LogLevel::Debug | LogLevel::Info => false,
            })
            .filter(|e| !allow.iter().any(|r| r.is_match(&e.message)))
            .cloned()
            .collect()
    }

    fn find_matching(&self, matcher: &SignalMatcher, window: Window) -> Option<LogEntry> {
        let cutoff = self.window_cutoff(window);
        self.inner
            .buffer
            .read()
            .expect("poisoned")
            .iter()
            .find(|e| e.ms_since_start >= cutoff && matcher.matches(e))
            .cloned()
    }

    fn window_cutoff(&self, window: Window) -> u64 {
        match window {
            Window::SinceRun => 0,
            Window::SinceMs(ms) => ms,
            Window::LastMs(ms) => self.ms_since_start().saturating_sub(ms),
        }
    }

    /// Try to match all matchers against the current buffer. Returns
    /// `Ok(Some(entries))` on success, `Ok(None)` if not all matched
    /// yet, `Err(OrderViolation)` if strict-order requirement was
    /// violated (an earlier pattern only appears after a later one).
    fn try_match_all(
        &self,
        matchers: &[SignalMatcher],
        order: SignalOrder,
    ) -> Result<Option<Vec<LogEntry>>, AwaitError> {
        let buf = self.inner.buffer.read().expect("poisoned");
        // For Any-order: each matcher independently → first match.
        // For Strict-order: matcher i's chosen entry must have
        // ms_since_start >= matcher i-1's chosen entry ms_since_start.
        let mut chosen: Vec<Option<LogEntry>> = vec![None; matchers.len()];
        match order {
            SignalOrder::Any => {
                for (i, m) in matchers.iter().enumerate() {
                    chosen[i] = buf.iter().find(|e| m.matches(e)).cloned();
                }
            }
            SignalOrder::Strict => {
                // Strict order = each next match must appear at a
                // higher BUFFER INDEX than the previous. Using
                // ms_since_start alone can't tell apart entries pushed
                // in the same millisecond (which is common for test
                // signals emitted in a burst). Buffer index = strict
                // temporal ordering.
                let mut min_index: usize = 0;
                for (i, m) in matchers.iter().enumerate() {
                    let mut chosen_idx: Option<usize> = None;
                    for (idx, entry) in buf.iter().enumerate() {
                        if idx >= min_index && m.matches(entry) {
                            chosen_idx = Some(idx);
                            break;
                        }
                    }
                    if let Some(idx) = chosen_idx {
                        min_index = idx + 1;
                        chosen[i] = Some(buf[idx].clone());
                    }
                }
                // Detect eager order violation: if this pattern is
                // absent from the strict scan but present earlier in
                // the buffer than a later matcher's chosen index, the
                // sequence is out of order — surface immediately.
                for (i, m) in matchers.iter().enumerate() {
                    if chosen[i].is_some() {
                        continue;
                    }
                    let earliest = buf.iter().enumerate().find(|(_, e)| m.matches(e));
                    if let Some((earliest_idx, earliest_entry)) = earliest {
                        #[allow(clippy::needless_range_loop)]
                        for j in (i + 1)..matchers.len() {
                            if let Some(later) = &chosen[j] {
                                // Find the later's buffer index.
                                let later_idx =
                                    buf.iter().position(|e| e == later).unwrap_or(usize::MAX);
                                if earliest_idx < later_idx {
                                    return Err(AwaitError::OrderViolation {
                                        index: i,
                                        regex: m.regex.as_str().to_string(),
                                        found_ms: earliest_entry.ms_since_start,
                                        prev_ms: later.ms_since_start,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        if chosen.iter().all(|x| x.is_some()) {
            let chosen = chosen.into_iter().flatten().collect();
            Ok(Some(chosen))
        } else {
            Ok(None)
        }
    }

    fn first_unmet(&self, matchers: &[SignalMatcher], _window: Window) -> usize {
        let buf = self.inner.buffer.read().expect("poisoned");
        for (i, m) in matchers.iter().enumerate() {
            if !buf.iter().any(|e| m.matches(e)) {
                return i;
            }
        }
        0
    }
}
