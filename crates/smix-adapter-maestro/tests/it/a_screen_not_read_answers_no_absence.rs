//! A flow's checks that something is not on screen answer only about a
//! screen that held the app. On a screen without it a condition looks
//! again for three seconds and fails the step; a watch does not count the
//! look; nothing passes.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, RunStepReport, parse_flow_file};
use smix_sdk::FailureCode;

const BANNER: &str = r#"{ id="banner" }"#;

fn flow(yaml: &str) -> smix_adapter_maestro::Flow {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("flow.yaml");
    std::fs::write(&path, format!("appId: com.t.p\n---\n{yaml}")).expect("write flow");
    parse_flow_file(&path).expect("the flow parses")
}

fn base() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn unread_banner() -> SilentMockApp {
    SilentMockApp {
        unread: vec![BANNER.into()],
        ..SilentMockApp::default()
    }
}

async fn fails_not_read(app: &SilentMockApp, yaml: &str) -> String {
    match Adapter::new(app, base()).run(&flow(yaml)).await {
        Err(RunError::Sdk(f)) => {
            assert_eq!(f.code, FailureCode::ScreenNotRead, "{}", f.message);
            f.message
        }
        other => panic!("a screen without the app answered: {other:?}"),
    }
}

fn tapped(app: &SilentMockApp) -> bool {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .any(|c| c.starts_with("tap"))
}

#[tokio::test(start_paused = true)]
async fn a_when_not_visible_on_a_screen_not_read_fails_the_step() {
    let app = unread_banner();
    let began = tokio::time::Instant::now();
    let said = fails_not_read(
        &app,
        "- runFlow:\n    when:\n      notVisible:\n        id: banner\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(said.contains("no application window"), "{said}");
    assert!(began.elapsed() >= std::time::Duration::from_secs(3));
    assert!(!tapped(&app), "a branch was taken");
}

#[tokio::test(start_paused = true)]
async fn a_repeat_while_not_visible_neither_loops_nor_ends() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- repeat:\n    while:\n      notVisible:\n        id: banner\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(!tapped(&app), "the loop ran");
}

#[tokio::test(start_paused = true)]
async fn a_run_script_when_not_visible_is_neither_run_nor_skipped() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- runScript:\n    file: a.js\n    when:\n      notVisible:\n        id: banner\n",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_chain_whose_tree_layer_is_unread_and_none_seen_is_not_absent() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- runFlow:\n    when:\n      notVisible:\n        fallback:\n          - id: banner\n          - id: elsewhere\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
    // a layer seen still decides it, unread or not
    let app = SilentMockApp {
        on_screen: vec![r#"{ id="elsewhere" }"#.into()],
        ..unread_banner()
    };
    let report = Adapter::new(&app, base())
        .run(&flow(
            "- runFlow:\n    when:\n      notVisible:\n        fallback:\n          - id: banner\n          - id: elsewhere\n    commands:\n      - tapOn:\n          id: go\n",
        ))
        .await
        .expect("a seen layer answers");
    assert!(matches!(report.steps[0], RunStepReport::Skipped { .. }));
}

#[tokio::test(start_paused = true)]
async fn a_wait_for_it_to_go_on_a_screen_not_read_fails_and_says_no_pause() {
    let app = unread_banner();
    let flow = flow("- extendedWaitUntil:\n    notVisible:\n      id: banner\n    timeout: 1000\n");
    let warnings: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let seen = std::sync::Arc::clone(&warnings);
    let ran = Adapter::new(&app, base())
        .with_warn(move |w| seen.lock().unwrap().push(w.to_string()))
        .run(&flow)
        .await;
    match ran {
        Err(RunError::Sdk(f)) => {
            assert_eq!(f.code, FailureCode::ScreenNotRead);
            assert!(
                f.unread_looks.is_some_and(|n| n >= 2),
                "{:?}",
                f.unread_looks
            );
        }
        other => panic!("passed: {other:?}"),
    }
    let warnings = warnings.lock().unwrap();
    assert!(
        !warnings.iter().any(|w| w.contains("waited for nothing")),
        "{warnings:?}"
    );
}

#[tokio::test]
async fn an_assert_not_visible_on_a_screen_not_read_fails_even_when_optional() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- assertNotVisible:\n    id: banner\n    optional: true\n",
    )
    .await;
}

#[tokio::test]
async fn a_watch_whose_every_look_was_unread_knows_nothing() {
    let app = unread_banner();
    let said = fails_not_read(
        &app,
        "- neverVisible:\n    id: banner\n    optional: true\n    during:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(said.contains("neverVisible: none of its looks"), "{said}");
    let app = unread_banner();
    fails_not_read(
        &app,
        "- stays:\n    notVisible: { id: banner }\n    during:\n      - tapOn:\n          id: go\n",
    )
    .await;
}
