//! Where one smix process spends its time.
//!
//! With `SMIX_TIMING` set, code marks what it is doing with [`span`] (or
//! [`span_with`] when the name has to be built), and the process prints
//! every span with [`report`] before it exits. Unset, a span is one
//! relaxed load and nothing is recorded or allocated.

use std::borrow::Cow;
use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const UNKNOWN: u8 = 0;
const OFF: u8 = 1;
const ON: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNKNOWN);
static ORIGIN: OnceLock<Instant> = OnceLock::new();
static SPANS: Mutex<Vec<Record>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq)]
struct Record {
    name: Cow<'static, str>,
    start: Duration,
    len: Duration,
}

/// Whether spans are being recorded: `SMIX_TIMING` is set to anything
/// other than empty or `0`. Read once per process.
pub fn enabled() -> bool {
    match STATE.load(Ordering::Relaxed) {
        ON => true,
        OFF => false,
        _ => {
            let on = std::env::var_os("SMIX_TIMING").is_some_and(|v| !v.is_empty() && v != "0");
            set(on);
            on
        }
    }
}

fn set(on: bool) {
    if on {
        origin();
    }
    STATE.store(if on { ON } else { OFF }, Ordering::Relaxed);
}

fn origin() -> Instant {
    *ORIGIN.get_or_init(Instant::now)
}

/// Fix the moment spans are counted from. Called first thing in `main`, so
/// that the total covers the whole process; without it the first span
/// starts the clock.
pub fn start() {
    if enabled() {
        origin();
    }
}

/// A span in progress; it is recorded when dropped.
#[must_use = "a span measures until it is dropped"]
pub struct Span(Option<(Cow<'static, str>, Instant)>);

impl Drop for Span {
    fn drop(&mut self) {
        if let Some((name, since)) = self.0.take() {
            push(name, since, Instant::now());
        }
    }
}

/// Time from now until the returned guard is dropped, under `name`.
pub fn span(name: &'static str) -> Span {
    if enabled() {
        Span(Some((Cow::Borrowed(name), Instant::now())))
    } else {
        Span(None)
    }
}

/// [`span`] for a name that has to be built; `name` runs only when
/// recording is on.
pub fn span_with(name: impl FnOnce() -> String) -> Span {
    if enabled() {
        Span(Some((Cow::Owned(name()), Instant::now())))
    } else {
        Span(None)
    }
}

/// Record a span that ran from `since` until now.
pub fn mark(name: &'static str, since: Instant) {
    if enabled() {
        push(Cow::Borrowed(name), since, Instant::now());
    }
}

/// Record spans another process timed, back to back in the order given,
/// the last ending now. `spans` runs only when recording is on.
pub fn sequence_ending_now(spans: impl FnOnce() -> Vec<(String, Duration)>) {
    if !enabled() {
        return;
    }
    let spans = spans();
    let now = Instant::now();
    let total: Duration = spans.iter().map(|(_, len)| *len).sum();
    let mut at = now.checked_sub(total).unwrap_or(now);
    for (name, len) in spans {
        push(Cow::Owned(name), at, at + len);
        at += len;
    }
}

fn push(name: Cow<'static, str>, since: Instant, until: Instant) {
    let origin = origin();
    let record = Record {
        name,
        start: since.saturating_duration_since(origin),
        len: until.saturating_duration_since(since),
    };
    SPANS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(record);
}

/// Print every span recorded so far to stderr, in the order they began,
/// then the total and how much of it no span covered. Prints nothing when
/// recording is off.
pub fn report() {
    if !enabled() {
        return;
    }
    let total = origin().elapsed();
    let mut spans = std::mem::take(
        &mut *SPANS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    let text = render(&mut spans, total);
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

fn render(spans: &mut [Record], total: Duration) -> String {
    spans.sort_by_key(|r| r.start);
    let mut out = String::new();
    for r in spans.iter() {
        out.push_str(&format!(
            "timing: {:>6} ms {:>6} ms  {}\n",
            r.start.as_millis(),
            r.len.as_millis(),
            r.name
        ));
    }
    let covered = covered(spans, total);
    out.push_str(&format!(
        "timing: total {} ms, untracked {} ms\n",
        total.as_millis(),
        total.saturating_sub(covered).as_millis()
    ));
    out
}

/// Length of the union of the spans, clipped to `total`. Expects `spans`
/// sorted by start.
fn covered(spans: &[Record], total: Duration) -> Duration {
    let mut sum = Duration::ZERO;
    let mut reach = Duration::ZERO;
    for r in spans {
        let end = (r.start + r.len).min(total);
        let from = r.start.max(reach);
        if end > from {
            sum += end - from;
            reach = end;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    // the two tests below change the process-wide switch and span list
    static GLOBAL: Mutex<()> = Mutex::new(());

    fn rec(name: &'static str, start: u64, len: u64) -> Record {
        Record {
            name: Cow::Borrowed(name),
            start: Duration::from_millis(start),
            len: Duration::from_millis(len),
        }
    }

    #[test]
    fn overlapping_and_nested_spans_are_covered_once() {
        let mut spans = vec![
            rec("b", 5, 10),
            rec("a", 0, 10),
            rec("inner", 2, 3),
            rec("c", 30, 5),
        ];
        let text = render(&mut spans, Duration::from_millis(40));
        // a∪b covers 0..15, c covers 30..35: 20 of 40
        assert!(
            text.ends_with("timing: total 40 ms, untracked 20 ms\n"),
            "{text}"
        );
        let names: Vec<_> = text.lines().filter_map(|l| l.split("  ").last()).collect();
        assert_eq!(names[..4], ["a", "inner", "b", "c"]);
    }

    #[test]
    fn a_span_past_the_total_is_clipped() {
        let mut spans = vec![rec("long", 10, 100)];
        let text = render(&mut spans, Duration::from_millis(50));
        assert!(text.ends_with("untracked 10 ms\n"), "{text}");
    }

    #[test]
    fn spans_another_process_timed_go_back_to_back_ending_now() {
        let _g = GLOBAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        set(true);
        // the spans end now and began 40 ms ago, after the clock started
        std::thread::sleep(Duration::from_millis(50));
        let before = SPANS.lock().unwrap().len();
        sequence_ending_now(|| {
            vec![
                ("aim".to_owned(), Duration::from_millis(10)),
                ("touch".to_owned(), Duration::from_millis(30)),
            ]
        });
        let all = SPANS.lock().unwrap().clone();
        let (aim, touch) = (&all[before], &all[before + 1]);
        assert_eq!((aim.name.as_ref(), touch.name.as_ref()), ("aim", "touch"));
        assert_eq!(
            aim.start + aim.len,
            touch.start,
            "touch starts where aim ends"
        );
        SPANS.lock().unwrap().truncate(before);
    }

    #[test]
    fn nothing_is_recorded_while_off_and_spans_are_kept_while_on() {
        let _g = GLOBAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        SPANS.lock().unwrap().clear();
        set(false);
        drop(span("off"));
        mark("off too", Instant::now());
        assert!(SPANS.lock().unwrap().is_empty());
        set(true);
        drop(span_with(|| "on".to_owned()));
        let kept = std::mem::take(&mut *SPANS.lock().unwrap());
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].name, "on");
    }
}
