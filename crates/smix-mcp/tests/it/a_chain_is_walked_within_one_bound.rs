//! The MCP tools walk a `fallback` chain within one bound, every layer looked
//! at once a pass, and say how the chain ended under one name, whether a
//! layer hit, none did, or a layer's failure ended the walk.

use crate::bound_runner::{
    TOUCH, TREE, android_app_on, app_on, count, landed_on, node, screen, see_chain, tap_chain,
};
use crate::plain_runner::Answer;
use serde_json::json;
use smix_driver::chain::{Ended, FIELD, Hit};
use smix_mcp::bounded::{self, Failed};
use smix_mcp::read_back::{self, ReadBack};
use smix_mcp::timeout::ASSERT_VISIBLE;
use smix_mcp::{chain_look, tap_report};
use smix_sdk::{Selector, target_looked};
use std::time::{Duration, Instant};

/// `b` there from the fifth read of the tree on: both layers read the tree
/// once a pass while they are not there, so pass 3 reads the fifth (`a`) and
/// the sixth (`b`).
fn b_from_the_fifth_read() -> Vec<Answer> {
    let mut trees = vec![screen(&[]); 4];
    trees.push(screen(&["b"]));
    trees
}

fn id(v: &str) -> Selector {
    smix_sdk::id(v)
}

fn hit(layer: usize, of: &str, pass: u32) -> Hit {
    Hit {
        layer,
        selector: smix_selector::describe_selector(&id(of)),
        pass,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_later_layer_is_tapped_on_the_pass_it_shows_and_the_answer_says_which() {
    let (asked, app) = app_on(b_from_the_fifth_read(), landed_on("b"));
    let t = tap_chain(&app, &[id("a"), id("b")], Duration::from_secs(2))
        .await
        .expect("b comes on the third pass");
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());
    assert_eq!(t.hit, hit(1, "b", 3));
    assert_eq!(t.hit.selector, "{ id=\"b\" }");
    let looked = target_looked::fields(Duration::from_secs(2), t.spent);
    let answered = tap_report::with_chain(
        tap_report::acted("smix_tap", "x", &ReadBack::unread(read_back::NO_TARGET))
            .expect("an answer"),
        &Ended::Hit(t.hit.clone()),
        looked,
    );
    let fields = answered.structured_content.expect("structured");
    assert_eq!(
        fields[FIELD],
        json!({"layer":1,"selector":"{ id=\"b\" }","pass":3,"outcome":"hit"})
    );
    assert_eq!(fields[FIELD], Ended::Hit(t.hit).fields()[FIELD]);
    assert!(
        fields.get("ok").is_some() && fields.get("verified").is_some(),
        "{fields}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_that_missed_with_a_zero_bound_says_so_under_the_name() {
    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let failed = tap_chain(&app, &[id("a"), id("b")], Duration::ZERO)
        .await
        .expect_err("neither is there");
    assert_eq!(count(&asked, TOUCH), 0);
    assert_eq!(failed.said, "all 2 fallback layers missed (looked once)");
    assert_eq!(failed.chain, Some(Ended::Missed { passes: 1 }));
    let data = failed.data().expect("data");
    assert_eq!(
        data[FIELD],
        json!({"layer":null,"selector":null,"pass":1,"outcome":"missed"})
    );
    assert!(data[FIELD].get("layer").is_some() && data[FIELD].get("selector").is_some());
    assert_eq!(data["lookedOnce"], true);
    assert!(data["lookedMs"].is_u64(), "{data}");
    assert_eq!(failed.into_error().data, Some(data));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_that_missed_looked_for_the_whole_bound() {
    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let began = Instant::now();
    let failed = tap_chain(&app, &[id("a"), id("b")], Duration::from_millis(400))
        .await
        .expect_err("neither is there");
    assert!(
        began.elapsed() < Duration::from_millis(2400),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(count(&asked, TOUCH), 0);
    assert!(
        failed.said.ends_with("(looked for up to 400 ms)"),
        "{}",
        failed.said
    );
    let looked = failed.looked.clone().expect("looked");
    assert!(
        looked["lookedMs"].as_u64().expect("ms") >= 400,
        "{looked:?}"
    );
    let Some(Ended::Missed { passes }) = failed.chain else {
        panic!("{:?}", failed.chain)
    };
    assert!(passes >= 2, "{passes}");
    assert_eq!(failed.data().expect("data")[FIELD]["pass"], passes);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trailing_point_is_touched_once_the_bound_is_spent() {
    let point = Selector::Point { nx: 0.5, ny: 0.5 };
    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let began = Instant::now();
    let t = tap_chain(&app, &[id("a"), point.clone()], Duration::from_millis(400))
        .await
        .expect("the point is the last resort");
    assert!(began.elapsed() >= Duration::from_millis(400));
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());
    assert!(
        (Duration::from_millis(400)..Duration::from_millis(2400)).contains(&t.spent),
        "{:?}",
        t.spent
    );
    assert_eq!(t.hit.layer, 1);
    let looked = target_looked::fields(Duration::from_millis(400), t.spent);
    assert!((400..2400).contains(&looked["lookedMs"].as_u64().expect("milliseconds")));
    assert_eq!(looked["lookedOnce"], false);

    // a chain of one point is touched at once; the tree reads it makes are
    // the touch's own
    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let began = Instant::now();
    let t = tap_chain(&app, std::slice::from_ref(&point), Duration::from_secs(5))
        .await
        .expect("a chain of one point is touched at once");
    assert!(began.elapsed() < Duration::from_secs(1));
    assert_eq!(count(&asked, TOUCH), 1);
    assert_eq!((t.hit.layer, t.hit.pass), (0, 1));
    let the_touch_s_own = count(&asked, TREE);

    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let t = tap_chain(&app, &[id("a"), point], Duration::ZERO)
        .await
        .expect("after one pass");
    assert_eq!(count(&asked, TOUCH), 1);
    assert_eq!(
        count(&asked, TREE),
        the_touch_s_own + 1,
        "a is read once: {:?}",
        asked.methods()
    );
    assert_eq!(t.hit.pass, 1);
}

#[tokio::test]
async fn a_late_tree_target_wins_over_the_point() {
    let point = Selector::Point { nx: 0.5, ny: 0.5 };
    let (asked, app) = app_on(
        vec![screen(&[]), screen(&[]), screen(&["a"])],
        landed_on("a"),
    );
    let tapped = tap_chain(&app, &[id("a"), point], Duration::from_secs(2))
        .await
        .expect("a arrives before the bound ends");
    assert_eq!(
        Ended::Hit(tapped.hit).fields()[FIELD],
        json!({"layer":0,"selector":"{ id=\"a\" }","pass":3,"outcome":"hit"})
    );
    assert_eq!(count(&asked, TOUCH), 1);
    let requests = asked.lock().expect("requests");
    let fallback_touches = requests
        .iter()
        .filter(|(path, body)| {
            path == "/tap-at-norm-coord" && body["nx"] == 0.5 && body["ny"] == 0.5
        })
        .count();
    assert_eq!(fallback_touches, 0, "{requests:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_a_layer_s_failure_ended_says_which_layer() {
    let (asked, app) = app_on(
        vec![screen(&["a", "b"])],
        Answer::new("500 Internal Server Error", r#"{"error":"boom"}"#),
    );
    let failed = tap_chain(&app, &[id("a"), id("b")], Duration::from_secs(2))
        .await
        .expect_err("the touch failed");
    let ended = Ended::Failed {
        layer: 0,
        selector: "{ id=\"a\" }".into(),
        pass: 1,
    };
    assert_eq!(failed.chain, Some(ended));
    assert!(failed.looked.is_none());
    let data = failed.data().expect("data");
    assert_eq!(
        data,
        json!({"chainHit": {"layer":0,"selector":"{ id=\"a\" }","pass":1,"outcome":"failed"}})
    );
    let methods = asked.methods();
    let touched = methods.iter().position(|m| m == TOUCH).expect("a touch");
    let after = methods[touched..].iter().filter(|m| *m == TREE).count();
    assert_eq!(after, 0, "{methods:?}");
    assert_eq!(failed.into_error().data, Some(data));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seen_layer_answers_with_the_chain_and_how_long_it_looked() {
    let (asked, app) = app_on(vec![screen(&["b"])], landed_on("b"));
    let seen = see_chain(&app, &[id("a"), id("b")], 0)
        .await
        .expect("b is there");
    assert_eq!(seen.hit, hit(1, "b", 1));
    assert_eq!(count(&asked, TOUCH), 0);
    let said = format!("visible: {}", seen.hit.said());
    let answered = chain_look::seen(
        said,
        &Ended::Hit(seen.hit.clone()),
        target_looked::fields(Duration::ZERO, seen.spent),
    );
    let text = format!("{:?}", answered.content);
    assert!(
        text.contains("visible: fallback[1] { id=\\\"b\\\" }, pass 1"),
        "{text}"
    );
    let fields = answered.structured_content.expect("structured");
    assert_eq!(
        fields[FIELD],
        json!({"layer":1,"selector":"{ id=\"b\" }","pass":1,"outcome":"hit"})
    );
    assert_eq!(fields["lookedOnce"], true);
    assert!(fields["lookedMs"].is_u64(), "{fields}");
    assert!(
        fields.get("ok").is_none() && fields.get("verified").is_none(),
        "{fields}"
    );

    let (_, app) = app_on(b_from_the_fifth_read(), landed_on("b"));
    let seen = see_chain(&app, &[id("a"), id("b")], 2000)
        .await
        .expect("b comes on the third pass");
    assert_eq!(seen.hit, hit(1, "b", 3));
    let answered = chain_look::seen(
        format!("visible: {}", seen.hit.said()),
        &Ended::Hit(seen.hit),
        target_looked::fields(Duration::from_secs(2), seen.spent),
    );
    let fields = answered.structured_content.expect("structured");
    assert_eq!(
        fields[FIELD],
        json!({"layer":1,"selector":"{ id=\"b\" }","pass":3,"outcome":"hit"})
    );
    assert_eq!(fields["lookedOnce"], false);

    let target = id("b");
    let (_, app) = app_on(vec![screen(&["b"])], landed_on("b"));
    let look = ASSERT_VISIBLE
        .bound(Some(0), &target)
        .expect("single target bound");
    assert!(
        bounded::assert_visible(&app, &target, look)
            .await
            .expect("b is there")
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_not_seen_says_the_miss_under_the_name() {
    let (asked, app) = app_on(vec![screen(&[])], landed_on("a"));
    let failed: Failed = see_chain(&app, &[id("a"), id("b")], 0)
        .await
        .expect_err("neither is there");
    assert_eq!(failed.said, "all 2 fallback layers missed (looked once)");
    let data = failed.data().expect("data");
    assert_eq!(
        data[FIELD],
        json!({"layer":null,"selector":null,"pass":1,"outcome":"missed"})
    );
    assert_eq!(data["lookedOnce"], true);
    assert_eq!(count(&asked, TREE), 2);
    assert_eq!(count(&asked, TOUCH), 0);
}

/// A pass that read a screen without the app says nothing of its layers, so
/// a later pass may still tap one; none that did, the walk ends saying that
/// the screen was not read, and not that every layer missed.
#[tokio::test(flavor = "multi_thread")]
async fn a_pass_on_a_screen_without_the_app_is_walked_again() {
    let window = |kind: &str, children: Vec<smix_sdk::A11yNode>| {
        let mut content = node("android.widget.FrameLayout", None, 0.0, children);
        content.window = Some(
            serde_json::from_value(
                json!({"package": "jp.example.app", "kind": kind, "focused": true, "layer": 1}),
            )
            .expect("a window"),
        );
        let root = node("android.view.WindowRoot", None, 0.0, vec![content]);
        Answer::new("200 OK", serde_json::to_string(&root).expect("json"))
    };
    let without = || window("system", vec![]);
    let with_b = window("application", vec![node("button", Some("b"), 20.0, vec![])]);
    let mut trees = vec![without(); 4];
    trees.push(with_b);
    let (asked, app) = android_app_on(trees, landed_on("b"));
    let t = tap_chain(&app, &[id("a"), id("b")], Duration::from_secs(10))
        .await
        .expect("b comes with the app");
    assert_eq!(t.hit.layer, 1);
    assert_eq!(count(&asked, TOUCH), 1, "{:?}", asked.methods());

    let (asked, app) = android_app_on(vec![without()], landed_on("b"));
    let failed = tap_chain(&app, &[id("a"), id("b")], Duration::from_millis(400))
        .await
        .expect_err("the app never came");
    assert_eq!(count(&asked, TOUCH), 0);
    assert!(!failed.said.contains("layers missed"), "{}", failed.said);
    assert!(
        matches!(failed.chain, Some(Ended::Failed { layer: 0, pass, .. }) if pass >= 2),
        "{:?}",
        failed.chain
    );
}
