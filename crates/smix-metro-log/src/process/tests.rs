use super::*;
use crate::{SignalMatcher, Window};
use std::sync::{Arc, Mutex};
use std::time::Instant;

mod failing_pipes;

/// How long a test lets a program or a stop take before it counts as hung.
const HUNG_AFTER: Duration = Duration::from_secs(30);

/// Warnings a test pump said, each with the moment it arrived.
#[derive(Clone, Default)]
struct Said(Arc<Mutex<Vec<(Instant, String)>>>);

impl Said {
    fn sink(&self) -> impl FnMut(String) + Send + 'static {
        let list = self.0.clone();
        move |s| list.lock().unwrap().push((Instant::now(), s))
    }
    fn all(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(_, s)| s.clone())
            .collect()
    }
    fn arrivals(&self) -> Vec<Instant> {
        self.0.lock().unwrap().iter().map(|(t, _)| *t).collect()
    }
    /// The one warning; fails the test when there is not exactly one.
    fn one(&self) -> String {
        let all = self.all();
        assert_eq!(all.len(), 1, "exactly one warning, said: {all:?}");
        all[0].clone()
    }
}

fn sh(script: &str) -> (String, Vec<String>) {
    ("/bin/sh".into(), vec!["-c".into(), script.into()])
}

/// A word the warning is checked for must come from the program, not from
/// the command line the warning quotes.
fn not_in_script(script: &str, words: &[&str]) {
    for w in words {
        assert!(
            !script.contains(w),
            "`{w}` is in the script itself: {script}"
        );
    }
}

fn messages(tail: &MetroLogTail) -> Vec<String> {
    tail.snapshot().into_iter().map(|e| e.message).collect()
}

/// `ps -o stat= -p <pid>`: empty once the process is gone and reaped, `Z`
/// while it is a zombie.
fn stat(pid: u32) -> String {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The probe must see a process that is there, or an empty reading means
/// nothing.
fn calibrated() {
    let own = stat(std::process::id());
    assert!(
        !own.is_empty(),
        "probe blind: no stat for the test's own pid"
    );
    eprintln!("probe calibration: the test's own pid reads `{own}`");
}

fn running(pid: u32) {
    let s = stat(pid);
    assert!(
        !s.is_empty() && !s.starts_with('Z'),
        "not running before the stop: `{s}`"
    );
}

/// Poll until the pid is gone; on timeout fail with the last stat (`Z` =
/// not reaped, `S`/`R` = not killed).
async fn gone_within(pid: u32, bound: Duration) {
    let began = Instant::now();
    loop {
        let s = stat(pid);
        if s.is_empty() {
            return;
        }
        assert!(
            began.elapsed() < bound,
            "pid {pid} still there after the stop: `{s}`"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The pid the script printed as its first line.
async fn first_line_pid(tail: &MetroLogTail) -> u32 {
    let began = Instant::now();
    loop {
        if let Some(first) = tail.snapshot().first() {
            return first.message.parse().expect("the first line is a pid");
        }
        assert!(began.elapsed() < HUNG_AFTER, "the pid was never printed");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Start a pump on `script` the way the run does, with a test sink.
fn start(script: &str, tail: &MetroLogTail, said: &Said) -> SubscriberHandle {
    let (program, args) = sh(script);
    let (tx, rx) = watch::channel(false);
    let join = tokio::spawn(pump(program, args, tail.clone(), rx, said.sink()));
    SubscriberHandle::new(tx, join)
}

/// Run `script` to its own end (bounded) and return the tail.
async fn run_to_end(script: &str, said: &Said, bound: Duration) -> (MetroLogTail, Duration) {
    let tail = MetroLogTail::new();
    let (program, args) = sh(script);
    let (_tx, rx) = watch::channel(false);
    let began = Instant::now();
    tokio::time::timeout(bound, pump(program, args, tail.clone(), rx, said.sink()))
        .await
        .expect("the pump returned within its bound");
    (tail, began.elapsed())
}

#[tokio::test]
async fn each_line_a_program_prints_is_an_entry_a_signal_can_match() {
    let tail = MetroLogTail::new();
    let handle = ProcessSubscriber::start(
        "/bin/sh".into(),
        vec![
            "-c".into(),
            "echo starting; sleep 0.2; echo 'Insight: dev-mutate handled: push'; sleep 5".into(),
        ],
        tail.clone(),
    );
    let m = SignalMatcher::new("dev-mutate handled: push", None).unwrap();
    let hit = tail
        .await_signal(&m, Duration::from_secs(3), Window::SinceRun)
        .await
        .expect("the line was matched");
    assert!(hit.message.contains("handled"), "{}", hit.message);
    handle.join().await;
}

#[tokio::test]
async fn a_program_that_cannot_start_leaves_the_tail_empty() {
    let tail = MetroLogTail::new();
    let _h = ProcessSubscriber::start(
        "smix-test-program-that-does-not-exist".into(),
        vec![],
        tail.clone(),
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(tail.snapshot().is_empty());
}

#[tokio::test]
async fn a_program_that_cannot_start_says_so_once() {
    let said = Said::default();
    let (_tx, rx) = watch::channel(false);
    let tail = MetroLogTail::new();
    pump(
        "smix-test-program-that-does-not-exist".into(),
        vec![],
        tail.clone(),
        rx,
        said.sink(),
    )
    .await;
    assert!(said.one().contains("did not start"), "{:?}", said.all());
    assert_eq!(tail.snapshot().len(), 0);
}

#[tokio::test]
async fn a_line_that_is_not_utf8_is_kept_and_the_source_keeps_running() {
    calibrated();
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let handle = start(
        "echo $$; printf 'a\\377b\\nok\\n'; exec sleep 5",
        &tail,
        &said,
    );
    let pid = first_line_pid(&tail).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        messages(&tail),
        vec![pid.to_string(), "a\u{FFFD}b".to_string(), "ok".to_string()]
    );
    running(pid);
    handle.join().await;
    gone_within(pid, Duration::from_secs(2)).await;
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_program_that_ends_well_says_nothing() {
    let said = Said::default();
    let (tail, _) = run_to_end("echo hi", &said, HUNG_AFTER).await;
    assert_eq!(messages(&tail), vec!["hi".to_string()]);
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_program_that_ends_in_failure_says_its_status_and_its_words() {
    let script = "printf '%s%s\\n' b ad >&2; exit 3";
    not_in_script(script, &["bad"]);
    let said = Said::default();
    run_to_end(script, &said, HUNG_AFTER).await;
    let w = said.one();
    assert!(w.contains("exit status: 3") && w.contains("bad"), "{w}");
    assert!(w.contains("expect: signal"), "{w}");
    assert!(!w.contains("cut short"), "{w}");
}

#[tokio::test]
async fn standard_error_that_is_not_utf8_keeps_its_other_words() {
    let script = "printf 'In%s \\377 d%s\\n' valid ev >&2; exit 148";
    not_in_script(script, &["Invalid", "dev"]);
    let said = Said::default();
    run_to_end(script, &said, HUNG_AFTER).await;
    let w = said.one();
    assert!(w.contains("Invalid \u{FFFD} dev"), "{w}");
    assert!(w.contains("exit status: 148"), "{w}");
}

#[tokio::test]
async fn a_descendant_holding_standard_error_does_not_hold_the_warning_back() {
    let script = "printf '%s%s\\n' bo om >&2; sleep 5 >/dev/null & exit 3";
    not_in_script(script, &["boom"]);
    let said = Said::default();
    run_to_end(script, &said, Duration::from_millis(1500)).await;
    let w = said.one();
    assert!(w.contains("boom") && w.contains("exit status: 3"), "{w}");
    assert!(w.contains("cut short"), "{w}");
}

#[tokio::test]
async fn output_is_read_after_the_exit_and_the_warning_is_said_at_the_deadline() {
    let script = "printf '%s%s\\n' bo om >&2; (sleep 1; echo late) & exit 3";
    not_in_script(script, &["boom"]);
    let said = Said::default();
    let (tail, _) = run_to_end(script, &said, HUNG_AFTER).await;
    assert!(
        messages(&tail).contains(&"late".to_string()),
        "{:?}",
        messages(&tail)
    );
    let w = said.one();
    assert!(w.contains("boom") && w.contains("exit status: 3"), "{w}");
    assert!(w.contains("cut short"), "{w}");
}

#[tokio::test]
async fn a_program_that_closed_its_output_runs_until_the_run_stops() {
    calibrated();
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let handle = start("echo $$; exec >&-; exec sleep 5", &tail, &said);
    let pid = first_line_pid(&tail).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    running(pid);
    handle.join().await;
    gone_within(pid, Duration::from_secs(2)).await;
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_program_stopped_by_the_run_is_gone_when_the_stop_returns() {
    calibrated();
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let handle = start("echo $$; exec sleep 30", &tail, &said);
    let pid = first_line_pid(&tail).await;
    running(pid);
    handle.join().await;
    assert_eq!(stat(pid), "", "the first read after the stop");
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_program_that_ended_well_keeps_its_descendants_lines() {
    let script = "(i=0; while [ $i -lt 3 ]; do echo line$i; sleep 0.5; i=$((i+1)); done) & exit 0";
    let said = Said::default();
    let (tail, _) = run_to_end(script, &said, HUNG_AFTER).await;
    assert!(
        messages(&tail).contains(&"line2".to_string()),
        "{:?}",
        messages(&tail)
    );
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_last_line_without_a_newline_is_an_entry() {
    let said = Said::default();
    let (tail, _) = run_to_end("printf 'a\\nlast'", &said, HUNG_AFTER).await;
    assert_eq!(messages(&tail), vec!["a".to_string(), "last".to_string()]);
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn standard_error_is_kept_up_to_its_cap() {
    let said = Said::default();
    let script = "head -c 204800 /dev/zero | tr '\\0' x >&2; exit 3";
    run_to_end(script, &said, Duration::from_millis(2000)).await;
    let w = said.one();
    assert!(
        w.contains("exit status: 3") && w.contains("cut short"),
        "{}",
        &w[..200]
    );
    assert!(
        (60 * 1024..=65 * 1024).contains(&w.len()),
        "warning length {}",
        w.len()
    );
}

#[tokio::test]
async fn the_warning_is_said_once_while_the_run_goes_on_and_not_again_at_the_stop() {
    let script = "printf '%s%s\\n' bo om >&2; sleep 5 & exit 3";
    not_in_script(script, &["boom"]);
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let handle = start(script, &tail, &said);
    let began = Instant::now();
    while said.all().is_empty() {
        assert!(
            began.elapsed() < Duration::from_millis(1500),
            "no warning within 1500 ms"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let w = said.one();
    assert!(w.contains("boom") && w.contains("exit status: 3"), "{w}");
    assert!(w.contains("cut short"), "{w}");
    tokio::time::timeout(Duration::from_secs(2), handle.join())
        .await
        .expect("the stop after the exit returns");
    said.one();
}

#[tokio::test]
async fn a_warning_with_all_of_standard_error_is_said_at_once() {
    let script = "printf '%s%s\\n' b ad >&2; sleep 5 2>/dev/null & exit 3";
    not_in_script(script, &["bad"]);
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let began = Instant::now();
    let handle = start(script, &tail, &said);
    tokio::time::sleep(Duration::from_millis(700)).await;
    let w = said.one();
    let after = said.arrivals()[0] - began;
    eprintln!(
        "the warning arrived {} ms after the pump call",
        after.as_millis()
    );
    assert!(
        after < Duration::from_millis(450),
        "arrived after {after:?}"
    );
    assert!(w.contains("bad") && w.contains("exit status: 3"), "{w}");
    assert!(!w.contains("cut short"), "{w}");
    handle.join().await;
    said.one();
}

#[tokio::test]
async fn a_stop_inside_the_drain_window_says_nothing() {
    calibrated();
    let script = "echo $$; printf '%s%s\\n' bo om >&2; sleep 5 & exit 3";
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let began = Instant::now();
    let handle = start(script, &tail, &said);
    let pid = first_line_pid(&tail).await;
    // the pump reaped the program, so its exit is known to the loop
    gone_within(pid, Duration::from_millis(400)).await;
    let wait = Duration::from_millis(150).saturating_sub(began.elapsed());
    tokio::time::sleep(wait).await;
    assert!(
        began.elapsed() < STDERR_DRAIN,
        "the stop came after the drain window"
    );
    handle.join().await;
    assert_eq!(said.all(), Vec::<String>::new());
}

#[tokio::test]
async fn a_program_shut_down_by_the_run_says_nothing() {
    let (tail, said) = (MetroLogTail::new(), Said::default());
    let handle = start("sleep 30", &tail, &said);
    tokio::time::sleep(Duration::from_millis(100)).await;
    handle.join().await;
    assert_eq!(said.all(), Vec::<String>::new());
}
