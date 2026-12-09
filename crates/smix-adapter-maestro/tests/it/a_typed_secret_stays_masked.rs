//! A secret typed by one step stays masked in a later step's failure.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};

#[tokio::test]
async fn a_later_failure_that_quotes_a_typed_secret_shows_it_masked() {
    let app = SilentMockApp {
        asserts_fail: true,
        ..Default::default()
    };
    let env: std::collections::BTreeMap<String, String> =
        [("E2E_PW".to_string(), "hunter2-secret".to_string())].into();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- inputText: { secret: E2E_PW }\n- assertVisible: \"Signed in as hunter2-secret\"\n",
    )
    .unwrap();
    let base = tempfile::tempdir().expect("a base directory");
    let err = Adapter::new(&app, base.path().to_path_buf())
        .with_env(env)
        .run(&flow)
        .await
        .expect_err("the assertion fails");
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    assert!(failure.message.contains("step 2"), "{}", failure.message);
    assert!(!failure.message.contains("hunter2"), "{}", failure.message);
    assert!(failure.message.contains("***"), "{}", failure.message);
}
