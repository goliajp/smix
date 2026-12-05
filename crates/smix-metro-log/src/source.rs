use crate::{Inner, MetroLogTail};
use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Metro / expo log entry, normalized. Level is best-effort: metro
/// text-only lines get `LogLevel::Log`; JSON-formatted lines keep
/// their `level` if parseable.
///
/// `at` is a monotonic `Instant` used internally for retention math;
/// it is skipped during serialization (Instant has no `Default` /
/// Serde impl). Consumers who need to persist entries can use
/// `ms_since_start` — that IS serializable and monotonically ordered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Monotonic timestamp at ingest. Not serialized.
    #[serde(skip, default = "Instant::now")]
    pub at: Instant,
    /// Wall-clock ms since MetroLogTail::start (used for window math).
    pub ms_since_start: u64,
    pub level: LogLevel,
    pub message: String,
}

impl LogEntry {
    /// Construct with `ms_since_start` computed against a reference
    /// `Instant`. Used inside `MetroLogTail::push` — external callers
    /// should always go through push.
    pub fn new(level: LogLevel, message: String, ms_since_start: u64) -> Self {
        Self {
            at: Instant::now(),
            ms_since_start,
            level,
            message,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Log,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    /// Best-effort parse of a metro/expo-emitted level string.
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "debug" | "trace" => LogLevel::Debug,
            "info" => LogLevel::Info,
            "warn" | "warning" => LogLevel::Warn,
            "error" | "err" => LogLevel::Error,
            _ => LogLevel::Log,
        }
    }
}

impl MetroLogTail {
    /// Construct with default 300s retention and no allowlist.
    pub fn new() -> Self {
        Self::with_retain_secs(300)
    }

    pub fn with_retain_secs(retain_secs: u64) -> Self {
        Self {
            inner: Arc::new(Inner {
                start: Instant::now(),
                retain: Duration::from_secs(retain_secs),
                buffer: RwLock::new(VecDeque::new()),
                allowlist: RwLock::new(Vec::new()),
            }),
        }
    }

    /// Replace the allowlist. Each entry is a regex; if it fails to
    /// compile, returns the underlying `regex::Error` without
    /// mutating the current list.
    pub fn set_allowlist(&self, patterns: &[String]) -> Result<(), regex::Error> {
        let compiled: Result<Vec<Regex>, _> = patterns.iter().map(|p| Regex::new(p)).collect();
        let compiled = compiled?;
        *self.inner.allowlist.write().expect("poisoned") = compiled;
        Ok(())
    }

    /// Layer additional patterns onto the existing allowlist.
    /// Consumers can compose a per-scope allowlist on top of a base
    /// (.smix/config.yaml + per-scope + inline yaml).
    ///
    /// Layer merge semantics: append. A log entry that matches ANY
    /// layer's pattern is allowlisted. To reset, call
    /// [`Self::set_allowlist`] with the desired combined list.
    pub fn extend_allowlist(&self, patterns: &[String]) -> Result<(), regex::Error> {
        let compiled: Result<Vec<Regex>, _> = patterns.iter().map(|p| Regex::new(p)).collect();
        let compiled = compiled?;
        self.inner
            .allowlist
            .write()
            .expect("poisoned")
            .extend(compiled);
        Ok(())
    }

    /// Snapshot the currently-active allowlist. Used by consumers who
    /// need to reason about which layers are live before layering more.
    pub fn allowlist_patterns(&self) -> Vec<String> {
        self.inner
            .allowlist
            .read()
            .expect("poisoned")
            .iter()
            .map(|r| r.as_str().to_string())
            .collect()
    }

    /// Push an entry from the subscriber. Evicts entries older than
    /// `retain_secs` after each push. Caller supplies `level` +
    /// `message`; the timestamp / `ms_since_start` are stamped here.
    pub fn push(&self, level: LogLevel, message: String) {
        let now = Instant::now();
        let ms_since_start = now.duration_since(self.inner.start).as_millis() as u64;
        let entry = LogEntry {
            at: now,
            ms_since_start,
            level,
            message,
        };
        let cutoff = now
            .checked_sub(self.inner.retain)
            .unwrap_or(self.inner.start);
        let mut buf = self.inner.buffer.write().expect("poisoned");
        while let Some(front) = buf.front() {
            if front.at < cutoff {
                buf.pop_front();
            } else {
                break;
            }
        }
        buf.push_back(entry);
    }

    /// Snapshot of the current buffer contents. Cheap clone of
    /// entries; primarily used by tests.
    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.inner
            .buffer
            .read()
            .expect("poisoned")
            .iter()
            .cloned()
            .collect()
    }

    /// Milliseconds since the tail was constructed. The runtime
    /// remembers this at step-end to translate `sinceStep: N` yaml
    /// windows into `Window::SinceMs`.
    pub fn ms_since_start(&self) -> u64 {
        Instant::now().duration_since(self.inner.start).as_millis() as u64
    }
}

impl Default for MetroLogTail {
    fn default() -> Self {
        Self::new()
    }
}
