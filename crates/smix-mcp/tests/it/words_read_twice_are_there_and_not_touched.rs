//! Words recognition reads in two places answer an assertion and are not
//! tapped; a chain passes that layer over for one that names one place.

use super::bound_runner::{TOUCH, app_on_with, count, landed_on, screen};
use super::plain_runner::{Answer, Asked};
use serde_json::json;
use smix_mcp::bounded;
use smix_mcp::timeout::{self, Honouring, Look};
use smix_sdk::{App, Selector};

fn twice() -> (Asked, App) {
    app_on_with(
        vec![screen(&["late"])],
        landed_on("late"),
        [(
            "/find-text-by-ocr",
            Answer::new(
                "200 OK",
                r#"{"ok":true,"found":true,"places":[[0.1,0.2,0.4,0.1],[0.1,0.6,0.4,0.1]]}"#,
            ),
        )],
    )
}

fn selector(of: serde_json::Value) -> Selector {
    serde_json::from_value(of).expect("a selector")
}

fn look(row: &Honouring, sel: &Selector) -> Look {
    row.bound(Some(300), sel).expect("accept bound")
}

#[tokio::test]
async fn an_assertion_sees_them() {
    let (_, app) = twice();
    let sel = selector(json!({"ocrText": "Again"}));
    bounded::assert_visible(&app, &sel, look(&timeout::ASSERT_VISIBLE, &sel))
        .await
        .expect("on screen, twice");
}

#[tokio::test]
async fn a_tap_refuses_them_and_a_chain_that_has_nothing_else() {
    for sel in [
        json!({"ocrText": "Again"}),
        json!({"fallback": [{"id": "never-there"}, {"ocrText": "Again"}]}),
    ] {
        let (asked, app) = twice();
        let sel = selector(sel);
        let failure = bounded::tap(&app, &sel, look(&timeout::TAP, &sel))
            .await
            .expect_err("two places");
        for words in ["AMBIGUOUS", "in 2 places", "(0.300, 0.250), (0.300, 0.650)"] {
            assert!(failure.said.contains(words), "{words}: {}", failure.said);
        }
        assert_eq!(count(&asked, TOUCH), 0, "{:?}", asked.methods());
    }
}

#[tokio::test]
async fn a_chain_goes_on_to_a_layer_that_names_one_place() {
    let (asked, app) = twice();
    let sel = selector(json!({"fallback": [{"ocrText": "Again"}, {"id": "late"}]}));
    bounded::tap(&app, &sel, look(&timeout::TAP, &sel))
        .await
        .expect("the second layer is one element");
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());
}
