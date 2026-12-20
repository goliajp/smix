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

const THE_APP_WITH_THE_BANNER: &str = r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"application","package":"dev.smix.fixture","focused":true},"children":[{"rawType":"android.widget.TextView","identifier":"banner","bounds":{"x":0,"y":300,"w":1080,"h":120},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}]}]}"#;

fn single() -> (Selector, Vec<Selector>) {
    let sel = smix_sdk::id("banner");
    (sel.clone(), vec![sel])
}

fn chain() -> (Selector, Vec<Selector>) {
    let layers = vec![smix_sdk::id("toast"), smix_sdk::id("banner")];
    (
        Selector::Fallback {
            fallback: layers.clone(),
        },
        layers,
    )
}

/// What `smix_find` decides on `tree`, and how many trees it read.
async fn find_on(
    tree: &'static str,
    (sel, layers): (Selector, Vec<Selector>),
) -> (Result<Option<usize>, String>, usize) {
    let (app, asked) = android(&[("/tree", Answer::new("200 OK", tree))]);
    let found = smix_mcp::chain_look::visible_now(&app, &sel, &layers)
        .await
        .map_err(|e| e.to_prompt());
    let trees = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count();
    (found, trees)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_find_on_a_screen_without_the_app_is_no_false() {
    for form in [single(), chain()] {
        let (found, trees) = find_on(STATUS_BAR_ONLY, form).await;
        let said = found.expect_err("a no on a screen without the app");
        assert!(said.starts_with("FAIL [SCREEN_NOT_READ]"), "{said}");
        assert!(trees >= 2, "looked {trees} times");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_find_on_a_read_screen_answers_at_its_first_look() {
    let (found, trees) = find_on(THE_APP_WITH_THE_BANNER, single()).await;
    assert_eq!(found, Ok(Some(0)));
    assert_eq!(trees, 1);
    let (found, trees) = find_on(THE_APP_WITH_THE_BANNER, chain()).await;
    assert_eq!(found, Ok(Some(1)));
    assert_eq!(trees, 2, "one tree a layer");
    let gone = THE_APP_WITH_THE_BANNER.replace("\"banner\"", "\"other\"");
    let gone: &'static str = Box::leak(gone.into_boxed_str());
    let (found, trees) = find_on(gone, single()).await;
    assert_eq!(found, Ok(None));
    assert_eq!(trees, 1);
}

/// The chain `smix_assert_visible` waits for: an unread pass is one more
/// miss of that wait, so the wait ends at its own bound, not 3 s later and
/// not with `SCREEN_NOT_READ`.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_for_a_chain_on_a_screen_not_read_ends_at_its_own_bound() {
    let (_, layers) = chain();
    let (app, asked) = android(&[("/tree", Answer::new("200 OK", STATUS_BAR_ONLY))]);
    let bound = std::time::Duration::from_millis(500);
    let began = std::time::Instant::now();
    let Err(failed) = bounded::see_chain(&app, &layers, bound).await else {
        panic!("seen on a screen without the app");
    };
    let took = began.elapsed();
    assert!(
        matches!(failed.chain, Some(smix_driver::chain::Ended::Missed { .. })),
        "{}",
        failed.said
    );
    assert!(took < std::time::Duration::from_secs(2), "took {took:?}");
    let trees = asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == "/tree")
        .count();
    assert!(trees >= 2, "looked {trees} times");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wait_for_a_chain_over_an_unread_then_read_screen_sees_it() {
    let (_, layers) = chain();
    let (app, _) = android(&[
        ("/tree", Answer::new("200 OK", STATUS_BAR_ONLY)),
        ("/tree", Answer::new("200 OK", STATUS_BAR_ONLY)),
        ("/tree", Answer::new("200 OK", THE_APP_WITH_THE_BANNER)),
    ]);
    let began = std::time::Instant::now();
    let seen = bounded::see_chain(&app, &layers, std::time::Duration::from_secs(2))
        .await
        .map_err(|f| f.said)
        .expect("seen once the app's window was read");
    assert_eq!(seen.hit.layer, 1);
    assert!(began.elapsed() < std::time::Duration::from_secs(2));
}
