//! A launch whose app hands over to another is asked about the other: the
//! request names it as `front`, and the answer says which bundle its word
//! is about.

use crate::plain_runner::{Answer, runner};
use smix_runner_client::HttpRunnerClient;

#[tokio::test]
async fn a_launch_asked_about_another_app_in_front_names_it_and_reads_whose_word_it_is() {
    let (port, asked) = runner(
        &[(
            "/app/launched",
            Answer::new(
                "200 OK",
                r#"{"ok":true,"seen":"running-background","of":"com.apple.Preferences"}"#,
            ),
        )],
        Answer::new("404 Not Found", ""),
    );
    let client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    let seen = client
        .app_launched("jp.golia.smix.fixture", Some("com.apple.Preferences"))
        .await
        .expect("answered");
    assert_eq!(seen.seen, "running-background");
    assert_eq!(seen.of.as_deref(), Some("com.apple.Preferences"));
    assert_eq!(
        *asked.lock().expect("log"),
        [(
            "/app/launched".to_owned(),
            serde_json::json!({
                "bundleId": "jp.golia.smix.fixture",
                "front": "com.apple.Preferences"
            })
        )]
    );
}
