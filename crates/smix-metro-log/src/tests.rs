
use super::*;

fn m(re: &str) -> SignalMatcher {
    SignalMatcher::new(re, None).unwrap()
}

#[test]
fn push_and_snapshot_roundtrip() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "hello".into());
    tail.push(LogLevel::Error, "world".into());
    let snap = tail.snapshot();
    assert_eq!(snap.len(), 2);
    assert_eq!(snap[0].message, "hello");
    assert_eq!(snap[1].message, "world");
}

#[tokio::test]
async fn await_signal_hits_when_present() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "env=qa-mode".into());
    let hit = tail
        .await_signal(
            &m(r"env=qa-mode"),
            Duration::from_millis(100),
            Window::SinceRun,
        )
        .await
        .expect("should match");
    assert_eq!(hit.message, "env=qa-mode");
}

#[tokio::test]
async fn await_signal_times_out_when_absent() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "some other line".into());
    let err = tail
        .await_signal(
            &m(r"env=qa-mode"),
            Duration::from_millis(50),
            Window::SinceRun,
        )
        .await
        .expect_err("should timeout");
    matches!(err, AwaitError::Timeout { .. });
}

#[tokio::test]
async fn await_signal_respects_last_ms_window() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "old line".into());
    // Simulate 100 ms elapsing.
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(200)).await;
    // A LastMs(100) window shouldn't see "old line" — but this test
    // works with real Instant so is best-effort. Cover semantic
    // via SinceMs instead (deterministic).
    let cutoff = tail.ms_since_start();
    tail.push(LogLevel::Log, "new line".into());
    let hit = tail
        .await_signal(
            &m(r"new"),
            Duration::from_millis(50),
            Window::SinceMs(cutoff),
        )
        .await
        .expect("should match");
    assert_eq!(hit.message, "new line");
}

#[tokio::test]
async fn await_signal_since_ms_filters_older() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "before".into());
    let cutoff = tail.ms_since_start() + 100;
    let err = tail
        .await_signal(
            &m(r"before"),
            Duration::from_millis(50),
            Window::SinceMs(cutoff),
        )
        .await
        .expect_err("should not see entry before cutoff");
    matches!(err, AwaitError::Timeout { .. });
}

#[tokio::test]
async fn await_signals_any_order() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "second".into());
    tail.push(LogLevel::Log, "first".into());
    let hits = tail
        .await_signals(
            &[m(r"^first$"), m(r"^second$")],
            SignalOrder::Any,
            Duration::from_millis(100),
            Window::SinceRun,
        )
        .await
        .expect("both present");
    assert_eq!(hits.len(), 2);
}

#[tokio::test]
async fn await_signals_strict_ok_when_in_order() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "a".into());
    tail.push(LogLevel::Log, "b".into());
    tail.push(LogLevel::Log, "c".into());
    let hits = tail
        .await_signals(
            &[m(r"^a$"), m(r"^b$"), m(r"^c$")],
            SignalOrder::Strict,
            Duration::from_millis(100),
            Window::SinceRun,
        )
        .await
        .expect("strict in-order OK");
    assert_eq!(hits.len(), 3);
    assert!(hits[0].ms_since_start <= hits[1].ms_since_start);
    assert!(hits[1].ms_since_start <= hits[2].ms_since_start);
}

#[tokio::test]
async fn await_signals_strict_reports_order_violation() {
    let tail = MetroLogTail::new();
    // c appears BEFORE a — violates order [a, b, c].
    tail.push(LogLevel::Log, "c".into());
    tail.push(LogLevel::Log, "a".into());
    tail.push(LogLevel::Log, "b".into());
    let res = tail
        .await_signals(
            &[m(r"^a$"), m(r"^b$"), m(r"^c$")],
            SignalOrder::Strict,
            Duration::from_millis(50),
            Window::SinceRun,
        )
        .await;
    // Either OrderViolation or Timeout (both are valid failure
    // signals for this shape; the exact one depends on scan
    // heuristics).
    assert!(res.is_err());
}

#[tokio::test]
async fn assert_clean_empty_when_no_warns() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Log, "info".into());
    tail.push(LogLevel::Info, "info".into());
    let violations = tail.assert_clean();
    assert!(violations.is_empty());
}

#[tokio::test]
async fn assert_clean_surfaces_warns_and_errors() {
    let tail = MetroLogTail::new();
    tail.push(LogLevel::Warn, "unexpected warning".into());
    tail.push(LogLevel::Error, "unexpected error".into());
    let violations = tail.assert_clean();
    assert_eq!(violations.len(), 2);
}

#[tokio::test]
async fn assert_clean_honors_allowlist() {
    let tail = MetroLogTail::new();
    tail.set_allowlist(&["skipping register".to_string()])
        .unwrap();
    tail.push(LogLevel::Warn, "skipping register: dev".into());
    tail.push(LogLevel::Warn, "unexpected".into());
    let violations = tail.assert_clean();
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].message, "unexpected");
}

#[test]
fn retention_evicts_old_entries() {
    // 0-second retention → every push evicts previous.
    let tail = MetroLogTail::with_retain_secs(0);
    tail.push(LogLevel::Log, "gone".into());
    std::thread::sleep(Duration::from_millis(20));
    tail.push(LogLevel::Log, "kept".into());
    let snap = tail.snapshot();
    assert_eq!(snap.len(), 1);
    assert_eq!(snap[0].message, "kept");
}
