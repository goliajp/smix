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
        "appId: com.t\n---\n- inputText: { secret: E2E_PW }\n- assertVisible: \"Signed in as HuNtEr2-SeCrEt, hunter2-secret\"\n",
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
    assert!(
        failure.message.contains("Signed in as ***, ***"),
        "{}",
        failure.message
    );
}

/// The failure of a flow whose comparison is refused, run with `E2E_PW` set to `value`.
async fn refused_comparison(steps: &str, value: &str) -> smix_sdk::ExpectationFailure {
    let app = SilentMockApp::default();
    let flow = parse_flow_yaml(&format!("appId: com.t\n---\n{steps}")).expect("the flow parses");
    let base = tempfile::tempdir().expect("a base directory");
    let err = Adapter::new(&app, base.path().to_path_buf())
        .with_env([("E2E_PW".to_string(), value.to_string())].into())
        .run(&flow)
        .await
        .expect_err("a comparison of two kinds is refused");
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    failure
}

#[tokio::test]
async fn a_refused_comparison_says_the_kinds_compared_and_not_the_secret() {
    let cases = [
        // not typed yet, so nothing masks it
        (
            "- assertTrue: \"${E2E_PW > 3}\"\n- inputText: { secret: E2E_PW }\n",
            "hunter2-secret",
        ),
        // typed, and spelled otherwise once its quote is escaped
        (
            "- inputText: { secret: E2E_PW }\n- assertTrue: \"${E2E_PW > 3}\"\n",
            "hunter2\"-secret",
        ),
        (
            "- assertTrue: \"${E2E_PW.contains(3)}\"\n",
            "hunter2-secret",
        ),
    ];
    let mut leaked = Vec::new();
    for (steps, value) in cases {
        let failure = refused_comparison(steps, value).await;
        let said = format!("{} {:?}", failure.message, failure.suggestions);
        assert!(said.contains("String("), "{steps}: {said}");
        assert!(said.contains("Number(3.0)"), "{steps}: {said}");
        assert!(said.contains("E2E_PW"), "{steps}: {said}");
        if said.contains("hunter2") {
            leaked.push(format!("{steps}: {said}"));
        }
    }
    assert!(leaked.is_empty(), "{}", leaked.join("\n"));
}
