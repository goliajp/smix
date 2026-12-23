//! smix-metro-log — metro / expo log tail + ring buffer + signal await.
//!
//! # Purpose
//!
//! Bridges the app-under-test's log output into smix as a first-class
//! **signal channel**. yaml flows can `expect.signal { regex, timeoutMs }`
//! or `expect.signals { [{regex}, ...], order: strict }` to assert on
//! state transitions the app declares — decoupling smix from what the
//! UI looks like at any instant.
//!
//! # Architecture
//!
//! ```text
//!   ┌─────────────────┐     WebSocket           ┌────────────────┐
//!   │ metro / expo    │  ─────────────────▶      │ MetroLogTail   │
//!   │ dev server      │     (or file tail)       │  ring buffer   │
//!   │ ws://127.0.0.1  │                          │  + allowlist   │
//!   │  :8081/logs     │                          └────────┬───────┘
//!   └─────────────────┘                                   │
//!                                                         │ await_signal
//!                                                         │ await_signals
//!                                                         │ assert_clean
//!                                                         ▼
//!                                              ┌────────────────────┐
//!                                              │ smix-adapter-      │
//!                                              │  maestro runtime   │
//!                                              │ (expect.signal /   │
//!                                              │  expect.signals)   │
//!                                              └────────────────────┘
//! ```
//!
//! # Time model
//!
//! - **Ring buffer** — stores the last `retain_secs` seconds of entries
//!   (default 300s). Entries older than the cutoff are evicted on push.
//! - **Windows** — `await_signal` accepts a `Window`:
//!   - `SinceStep(usize)` — logically "everything after step N ended"
//!   - `SinceRun` — since MetroLogTail was constructed (runner boot)
//!   - `LastMs(u64)` — trailing window (e.g. last 500 ms)
//!
//!   The adapter runtime tracks step boundaries and translates
//!   `SinceStep` to an absolute timestamp captured at step-end.
//! - **Poll frequency** — `await_signal` runs a scan loop at 25 ms
//!   intervals. Publishes into the ring buffer are unbounded (async
//!   channel + mutex-protected buffer) so the poll never misses.

use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use regex::Regex;
pub mod process;
pub mod stdin;
pub mod subscriber;
pub use process::ProcessSubscriber;
pub use stdin::StdinSubscriber;
pub use subscriber::{FileTailSubscriber, SubscriberHandle, WebSocketSubscriber, parse_log_line};

mod filter;
mod source;
pub use filter::{AwaitError, SignalMatcher, SignalOrder, Window};
pub use source::{LogEntry, LogLevel};

/// Ring-buffer + await surface for metro/expo logs.
///
/// Constructed once per runner session. Cloneable (internal state is
/// `Arc<RwLock<..>>`), so the subscriber task and the adapter runtime
/// can share it without a channel.
#[derive(Clone, Debug)]
pub struct MetroLogTail {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    start: Instant,
    retain: Duration,
    buffer: RwLock<VecDeque<LogEntry>>,
    /// Compiled allowlist for [`MetroLogTail::assert_clean`]. Any log
    /// entry whose message matches one of these is ignored for
    /// hygiene assertions.
    allowlist: RwLock<Vec<Regex>>,
}

#[cfg(test)]
mod tests;
