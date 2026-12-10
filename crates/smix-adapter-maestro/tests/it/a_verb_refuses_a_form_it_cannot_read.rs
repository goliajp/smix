//! A verb handed a selector form it does not read says so before it sends anything.

use crate::silent_app::SilentMockApp;
use smix_adapter_maestro::{Adapter, RunError, parse_flow_yaml};

#[tokio::test]
async fn copy_text_from_an_ocr_text_is_refused_by_name() {
    let app = SilentMockApp::default();
    let flow =
        parse_flow_yaml("appId: com.t\n---\n- copyTextFrom: { ocrText: \"Total\" }\n").unwrap();
    let base = tempfile::tempdir().expect("a base directory");
    let err = Adapter::new(&app, base.path().to_path_buf())
        .run(&flow)
        .await
        .expect_err("copyTextFrom does not read ocrText, so the step is refused");
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    assert!(
        failure
            .message
            .contains("`ocrText` is not read from the accessibility tree"),
        "{}",
        failure.message
    );
}
