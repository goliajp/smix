//! What a run's steps warned of is one list, the same whether the run passes
//! or fails, and no secret the run typed is in it.

use super::*;
use smix_metro_log::{LogLevel, MetroLogTail};
use std::sync::Arc;

struct Ran {
    result: Result<smix_adapter_maestro::RunReport, RunError>,
    /// What was printed, in order.
    printed: Vec<String>,
    kept: Vec<String>,
}

async fn ran(app: &MockApp, body: &str, logged: &[&str]) -> Ran {
    let printed: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut adapter = adapter(app, logged, &printed);
    let result = adapter.run(&flow(body)).await;
    let kept = adapter.warnings();
    let printed = printed.lock().unwrap().clone();
    Ran {
        result,
        printed,
        kept,
    }
}

fn flow(body: &str) -> smix_adapter_maestro::Flow {
    parse_inline(&format!("appId: com.t.u\n---\n{body}"))
}

fn adapter<'a>(
    app: &'a MockApp,
    logged: &[&str],
    printed: &Arc<Mutex<Vec<String>>>,
) -> Adapter<'a, MockApp> {
    let heard = Arc::clone(printed);
    let tail = MetroLogTail::new();
    for line in logged {
        tail.push(LogLevel::Warn, (*line).to_string());
    }
    let env = [
        ("E2E_PW", "hunter2-secret"),
        ("SHORTER", "hunter2"),
        ("DIGIT", "2"),
    ]
    .map(|(name, value)| (name.to_string(), value.to_string()))
    .into();
    Adapter::new(app, fixtures_dir())
        .with_env(env)
        .with_metro_tail(tail)
        .with_warn(move |w| heard.lock().unwrap().push(w.to_string()))
}

const TYPE: &str = "- inputText: { secret: E2E_PW }\n";
/// Warns, quoting what a secret is.
const QUOTES: &str =
    "- runFlow:\n    when:\n      true: \"${output['hunter2-secret']}\"\n    commands: [back]\n";
const CLEAN: &str = "- expect: { logClean: true }\n";

#[tokio::test]
async fn a_failed_run_keeps_its_warnings_in_order() {
    let app = MockApp::new();
    let body =
        format!("- runFlow:\n    when:\n      true: ${{output.a}}\n    commands: [back]\n{CLEAN}");
    let ran = ran(&app, &body, &["first", "second"]).await;
    assert!(ran.result.is_err());
    assert_eq!(ran.kept.len(), 3, "{:?}", ran.kept);
    assert!(ran.kept[0].contains("`output.a` was never set"));
    assert!(ran.kept[1].ends_with("first"), "{:?}", ran.kept);
    assert!(ran.kept[2].ends_with("second"), "{:?}", ran.kept);
    assert_eq!(ran.kept, ran.printed);
}

#[tokio::test]
async fn a_secret_typed_before_the_warning_is_in_neither_place() {
    let app = MockApp::new();
    let line = "login failed for hunter2-secret";
    let ran = ran(&app, &format!("{TYPE}{CLEAN}"), &[line]).await;
    assert!(ran.result.is_err());
    assert_eq!(ran.kept.len(), 1, "{:?}", ran.kept);
    assert!(
        ran.kept[0].ends_with("login failed for ***"),
        "{:?}",
        ran.kept
    );
    assert_eq!(ran.kept, ran.printed);
}

/// The warning is printed before the run knows the value is a secret, and
/// kept after.
#[tokio::test]
async fn a_secret_typed_after_the_warning_is_not_in_the_kept_list() {
    let app = MockApp::new();
    let body = format!(
        "- retry:\n    maxRetries: 1\n    commands:\n      - runFlow:\n          when:\n            true: \"${{output['hunter2-secret']}}\"\n          commands: [back]\n{TYPE}"
    );
    let ran = ran(&app, &body, &[]).await;
    let report = ran.result.expect("the run passes");
    assert!(!ran.kept.is_empty(), "{:?}", ran.printed);
    for w in &ran.kept {
        assert!(!w.contains("hunter2"), "{w}");
    }
    assert_eq!(report.warnings, ran.kept);
}

/// Masking the shorter of two secrets first would leave the rest of the
/// longer one readable.
#[tokio::test]
async fn a_secret_that_begins_another_leaves_nothing_of_it() {
    let app = MockApp::new();
    let body = format!("- inputText: {{ secret: SHORTER }}\n{TYPE}{CLEAN}");
    let ran = ran(&app, &body, &["login failed for hunter2-secret"]).await;
    assert_eq!(ran.kept.len(), 1, "{:?}", ran.kept);
    assert!(
        ran.kept[0].ends_with("login failed for ***"),
        "{:?}",
        ran.kept
    );
    assert_eq!(ran.kept, ran.printed);
}

/// The step's number is smix's own word, whatever the flow typed.
#[tokio::test]
async fn a_one_digit_secret_leaves_the_number_of_the_step() {
    let app = MockApp::new();
    let body = "- inputText: { secret: DIGIT }\n- runFlow:\n    when:\n      true: ${output.a}\n    commands: [back]\n";
    let ran = ran(&app, body, &[]).await;
    assert_eq!(ran.kept.len(), 1, "{:?}", ran.kept);
    assert!(ran.kept[0].starts_with("step 2, "), "{:?}", ran.kept);
    assert_eq!(ran.kept, ran.printed);
}

/// The shorter was known when the warning came, the longer only after it.
#[tokio::test]
async fn a_longer_secret_typed_after_the_warning_leaves_nothing_of_it() {
    let app = MockApp::new();
    let body = format!("- inputText: {{ secret: SHORTER }}\n{QUOTES}{TYPE}");
    let ran = ran(&app, &body, &[]).await;
    assert_eq!(ran.kept.len(), 1, "{:?}", ran.kept);
    assert!(ran.kept[0].contains("***"), "{:?}", ran.kept);
    assert!(!ran.kept[0].contains("secret"), "{:?}", ran.kept);
}

/// A signal drops the run where it stands, and its list is read then.
#[tokio::test]
async fn a_run_dropped_in_a_step_keeps_no_secret() {
    let app = MockApp::new();
    let printed = Arc::default();
    let mut adapter = adapter(&app, &[], &printed);
    let body = format!("{QUOTES}{TYPE}- expect: {{ signal: never, timeoutMs: 60000 }}\n");
    let flow = flow(&body);
    let run = adapter.run(&flow);
    assert!(
        tokio::time::timeout(std::time::Duration::from_secs(2), run)
            .await
            .is_err(),
        "the run ended by itself"
    );
    let kept = adapter.warnings();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(printed.lock().unwrap()[0].contains("hunter2-secret"));
    assert!(!kept[0].contains("hunter2"), "{kept:?}");
}
