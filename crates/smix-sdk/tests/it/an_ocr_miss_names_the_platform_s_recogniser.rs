//! A tap by OCR that found no text says how the platform's own recogniser reads:
//! Apple Vision on iOS, ML Kit's Latin script on Android.

use crate::plain_runner::{Answer, runner};
use smix_driver::Platform;
use smix_sdk::{
    AndroidDeviceControl, AndroidDriver, App, HttpRunnerClient, SimctlClient, SimctlDriver,
};
use std::time::Duration;

/// The hint of the miss, on `platform`.
async fn hint(platform: Platform) -> String {
    let unread = Answer::new("200 OK", r#"{"ok":true,"found":false}"#);
    let (port, _) = runner(
        &[("/find-text-by-ocr", unread)],
        Answer::new("404 Not Found", ""),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    let app = match platform {
        Platform::Ios => App::new(SimctlDriver::new(client), SimctlClient::new()),
        Platform::Android => App::new_with(
            Box::new(AndroidDriver::new(client)),
            Box::new(AndroidDeviceControl::new()),
        ),
    };
    let missed = app
        .tap_by_text_ocr("Go", &[], Duration::ZERO)
        .await
        .expect_err("no text");
    missed.hint.expect("a hint")
}

#[tokio::test]
async fn a_miss_on_android_does_not_blame_the_recogniser_of_ios() {
    let said = hint(Platform::Android).await;
    assert!(!said.contains("Apple Vision"), "{said}");
    assert!(said.contains("Latin script only"), "{said}");
}

#[tokio::test]
async fn a_miss_on_ios_names_its_own_recogniser() {
    let said = hint(Platform::Ios).await;
    assert!(said.contains("Apple Vision"), "{said}");
    assert!(!said.contains("Latin"), "{said}");
}
