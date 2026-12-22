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
    let heard = Arc::clone(&printed);
    let tail = MetroLogTail::new();
    for line in logged {
        tail.push(LogLevel::Warn, (*line).to_string());
    }
    let env = [("E2E_PW".to_string(), "hunter2-secret".to_string())].into();
    let mut adapter = Adapter::new(app, fixtures_dir())
        .with_env(env)
        .with_metro_tail(tail)
        .with_warn(move |w| heard.lock().unwrap().push(w.to_string()));
    let result = adapter
        .run(&parse_inline(&format!("appId: com.t.u\n---\n{body}")))
        .await;
    let kept = adapter.warnings().to_vec();
    let printed = printed.lock().unwrap().clone();
    Ran {
        result,
        printed,
        kept,
    }
}

const TYPE: &str = "- inputText: { secret: E2E_PW }\n";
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
