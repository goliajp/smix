//! The MCP absence tools answer only about a screen that held the app: on
//! an Android tree with the status bar alone, a single selector and a
//! chain both end with `SCREEN_NOT_READ`, never as gone.

use crate::a_key_claims_no_read_it_did_not_make::android;
use crate::plain_runner::Answer;
use smix_mcp::bounded;
use smix_mcp::timeout::ASSERT_NOT_VISIBLE;
use smix_sdk::Selector;

const STATUS_BAR_ONLY: &str = r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":132},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"system","package":"com.android.systemui"},"children":[]}]}"#;

async fn not_read(sel: Selector) -> String {
    let (app, asked) = android(&[("/tree", Answer::new("200 OK", STATUS_BAR_ONLY))]);
    let look = ASSERT_NOT_VISIBLE.bound(Some(300), &sel).expect("a bound");
    let failed = bounded::assert_not_visible(&app, &sel, look)
        .await
        .expect_err("gone on a screen without the app");
    let trees = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count();
    assert!(trees >= 2, "looked {trees} times");
    failed.said
}

#[tokio::test(flavor = "multi_thread")]
async fn a_single_selector_ends_with_the_code() {
    let said = not_read(smix_sdk::id("banner")).await;
    assert!(said.starts_with("FAIL [SCREEN_NOT_READ]"), "{said}");
    assert!(said.contains("no application window"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_ends_with_the_code() {
    let said = not_read(Selector::Fallback {
        fallback: vec![smix_sdk::id("banner"), smix_sdk::id("toast")],
    })
    .await;
    assert!(said.starts_with("FAIL [SCREEN_NOT_READ]"), "{said}");
}
