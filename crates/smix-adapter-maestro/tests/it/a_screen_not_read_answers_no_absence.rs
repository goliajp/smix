//! A flow's checks whether something is on screen answer only about a
//! screen that held the app. On a screen without it a condition looks
//! again for three seconds and fails the step; a watch does not count the
//! look; nothing passes and no branch is skipped.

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
    let app = unread_banner();
    fails_not_read(
        &app,
        "- runFlow:\n    optional: true\n    commands:\n      - assertNotVisible:\n          id: banner\n",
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

fn looks_at(app: &SilentMockApp, said: &str) -> usize {
    app.calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.ends_with(said))
        .count()
}

#[tokio::test(start_paused = true)]
async fn a_when_visible_on_a_screen_not_read_is_no_skipped_branch() {
    let app = unread_banner();
    let began = tokio::time::Instant::now();
    let said = fails_not_read(
        &app,
        "- runFlow:\n    when:\n      visible:\n        id: banner\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(said.contains("no application window"), "{said}");
    assert!(began.elapsed() >= std::time::Duration::from_secs(3));
    assert!(!tapped(&app), "a branch was taken");
}

#[tokio::test(start_paused = true)]
async fn a_repeat_while_visible_on_a_screen_not_read_neither_loops_nor_ends() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- repeat:\n    while:\n      visible:\n        id: banner\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(!tapped(&app), "the loop ran");
}

#[tokio::test(start_paused = true)]
async fn a_visible_chain_whose_tree_layer_is_unread_and_none_seen_is_no_answer() {
    let app = unread_banner();
    fails_not_read(
        &app,
        "- runFlow:\n    when:\n      visible:\n        fallback:\n          - id: banner\n          - id: elsewhere\n    commands:\n      - tapOn:\n          id: go\n",
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_when_visible_on_a_read_screen_answers_at_the_first_look() {
    let flow_text = "- runFlow:\n    when:\n      visible:\n        id: banner\n    commands:\n      - tapOn:\n          id: go\n";
    let shown = SilentMockApp {
        on_screen: vec![BANNER.into()],
        ..SilentMockApp::default()
    };
    let began = tokio::time::Instant::now();
    let report = Adapter::new(&shown, base())
        .run(&flow(flow_text))
        .await
        .expect("a read screen answers");
    assert!(matches!(report.steps[0], RunStepReport::Ok), "{report:?}");
    assert_eq!(looks_at(&shown, BANNER), 1);
    assert_eq!(began.elapsed(), std::time::Duration::ZERO);
    let gone = SilentMockApp::default();
    let report = Adapter::new(&gone, base())
        .run(&flow(flow_text))
        .await
        .expect("a read screen answers");
    assert!(matches!(report.steps[0], RunStepReport::Skipped { .. }));
    assert_eq!(looks_at(&gone, BANNER), 1);
}

#[tokio::test]
async fn a_stays_visible_whose_every_look_was_unread_knows_nothing() {
    let app = unread_banner();
    let said = fails_not_read(
        &app,
        "- stays:\n    visible: { id: banner }\n    during:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(!said.contains("was not on screen"), "{said}");
}

#[tokio::test]
async fn a_stays_shown_whose_every_tree_was_unread_knows_nothing() {
    let app = SilentMockApp {
        tree_unread: true,
        ..SilentMockApp::default()
    };
    let said = fails_not_read(
        &app,
        "- stays:\n    shown: { id: banner, atLeast: 0.5 }\n    during:\n      - tapOn:\n          id: go\n",
    )
    .await;
    assert!(!said.contains("not on the screen at all"), "{said}");
}

#[tokio::test(start_paused = true)]
async fn an_effect_meant_to_go_on_a_screen_not_read_is_not_known_to_have_gone() {
    let app = unread_banner();
    let ran = Adapter::new(&app, base())
        .run(&flow(
            "- tapOn:\n    id: go\n    until: { notVisible: { id: banner } }\n    within: 100\n    retries: 0\n",
        ))
        .await;
    match ran {
        Err(RunError::Sdk(f)) => {
            assert_eq!(f.code, FailureCode::ScreenNotRead, "{}", f.message);
            assert!(
                f.message.contains(
                    "whether { id=\"banner\" } went within 100 ms of the first is not known: \
                     the screen was not read at the end (SCREEN_NOT_READ)"
                ),
                "{}",
                f.message
            );
            assert!(!f.message.contains("did not happen"), "{}", f.message);
        }
        other => panic!("an unread screen showed the effect: {other:?}"),
    }
}

const BANNER_OR_WORDS: &str = "- extendedWaitUntil:\n    visible:\n      fallback:\n        - id: banner\n        - ocrText: Welcome\n    timeout: 500\n";

/// A wait for something to appear looks again on its own: a screen
/// without the app is one more miss of it, not 3 s more and not an end.
#[tokio::test(start_paused = true)]
async fn a_wait_to_appear_on_a_screen_not_read_ends_at_its_own_bound() {
    let app = unread_banner();
    let began = tokio::time::Instant::now();
    match Adapter::new(&app, base()).run(&flow(BANNER_OR_WORDS)).await {
        Err(RunError::Sdk(f)) => assert_eq!(f.code, FailureCode::Timeout, "{}", f.message),
        other => panic!("ended otherwise: {other:?}"),
    }
    let took = began.elapsed();
    assert!(
        took < std::time::Duration::from_secs(1),
        "the wait of 500 ms took {took:?}"
    );
    assert!(*app.unread_looks.lock().unwrap() >= 2);
}

#[tokio::test(start_paused = true)]
async fn a_wait_to_appear_over_an_unread_then_read_screen_sees_it() {
    let app = SilentMockApp {
        read_after: Some(1),
        ..unread_banner()
    };
    let began = tokio::time::Instant::now();
    Adapter::new(&app, base())
        .run(&flow(BANNER_OR_WORDS))
        .await
        .expect("seen once the app's window was read");
    assert!(began.elapsed() < std::time::Duration::from_millis(500));
    assert_eq!(*app.unread_looks.lock().unwrap(), 1);
}
