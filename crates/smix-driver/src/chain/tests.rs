use super::*;
use serde_json::json;
use smix_selector::{Modifiers, describe_selector};

/// Answers a hit at pass `hit_at`, fails at `fail_at` naming layer 1, and
/// counts its passes.
struct Counting {
    passes: u32,
    hit_at: Option<u32>,
    fail_at: Option<u32>,
}

impl Counting {
    fn new(hit_at: Option<u32>, fail_at: Option<u32>) -> Self {
        Self {
            passes: 0,
            hit_at,
            fail_at,
        }
    }
}

#[async_trait]
impl Pass for Counting {
    type Hit = u32;
    type Failure = &'static str;
    async fn look(&mut self, pass: u32) -> Result<Option<u32>, LayerFailed<&'static str>> {
        self.passes += 1;
        if self.fail_at == Some(pass) {
            return Err(LayerFailed {
                layer: 1,
                failure: "boom",
            });
        }
        Ok((self.hit_at == Some(pass)).then_some(pass))
    }
}

fn id(v: &str) -> Selector {
    Selector::Id {
        id: v.into(),
        modifiers: Modifiers::default(),
    }
}

#[tokio::test(start_paused = true)]
async fn a_zero_bound_is_one_pass_whatever_it_answers() {
    let mut never = Counting::new(None, None);
    let w = walked(Duration::ZERO, &mut never).await.expect("walked");
    assert_eq!((never.passes, w.passes, w.hit), (1, 1, None));
    let mut hit = Counting::new(Some(1), None);
    let w = walked(Duration::ZERO, &mut hit).await.expect("walked");
    assert_eq!((hit.passes, w.hit), (1, Some(1)));
}

#[tokio::test(start_paused = true)]
async fn a_hit_on_pass_three_ends_the_walk_there() {
    let began = tokio::time::Instant::now();
    let mut p = Counting::new(Some(3), None);
    let w = walked(Duration::from_millis(1000), &mut p)
        .await
        .expect("walked");
    assert_eq!((p.passes, w.passes, w.hit), (3, 3, Some(3)));
    assert_eq!(began.elapsed(), Duration::from_millis(200));
}

#[tokio::test(start_paused = true)]
async fn a_walk_that_never_hits_looks_until_the_bound() {
    let mut p = Counting::new(None, None);
    let w = walked(Duration::from_millis(1000), &mut p)
        .await
        .expect("walked");
    assert_eq!((p.passes, w.passes, w.hit), (11, 11, None));
    assert_eq!(w.spent, Duration::from_millis(1000));
    let mut p = Counting::new(None, None);
    let w = walked(Duration::from_millis(1500), &mut p)
        .await
        .expect("walked");
    assert_eq!((p.passes, w.passes), (13, 13));
}

#[tokio::test(start_paused = true)]
async fn a_layer_s_failure_ends_the_walk_and_names_the_layer() {
    let mut p = Counting::new(None, Some(2));
    let stopped = walked(Duration::from_millis(1000), &mut p)
        .await
        .expect_err("stopped");
    assert_eq!(p.passes, 2);
    assert_eq!(
        (stopped.layer, stopped.pass, stopped.failure),
        (1, 2, "boom")
    );
}

#[test]
fn a_trailing_point_is_kept_as_the_last_resort() {
    let point = Selector::Point { nx: 0.5, ny: 0.25 };
    let ocr: Selector = serde_json::from_value(json!({ "ocrText": "Go" })).expect("ocrText");
    let chain = [id("a"), point.clone()];
    let (layers, last) = layers_and_last_resort(&chain);
    assert_eq!((layers.len(), last), (1, Some((1, (0.5, 0.25)))));
    let chain = [point];
    let (layers, last) = layers_and_last_resort(&chain);
    assert_eq!((layers.len(), last), (0, Some((0, (0.5, 0.25)))));
    let chain = [id("a"), ocr];
    let (layers, last) = layers_and_last_resort(&chain);
    assert_eq!((layers.len(), last), (2, None));
}

fn three() -> (Hit, Ended) {
    let h = Hit {
        layer: 1,
        selector: describe_selector(&id("b")),
        pass: 3,
    };
    let f = Ended::Failed {
        layer: 0,
        selector: describe_selector(&id("a")),
        pass: 1,
    };
    (h, f)
}

#[test]
fn every_end_is_written_under_one_name_with_its_outcome() {
    let (h, f) = three();
    assert_eq!(h.selector, "{ id=\"b\" }");
    let fields = |e: &Ended| Value::Object(e.fields());
    assert_eq!(
        fields(&Ended::Hit(h.clone())),
        json!({"chainHit":{"layer":1,"selector":"{ id=\"b\" }","pass":3,"outcome":"hit"}})
    );
    let missed = Ended::Missed { passes: 11 };
    assert_eq!(
        fields(&missed),
        json!({"chainHit":{"layer":null,"selector":null,"pass":11,"outcome":"missed"}})
    );
    let item = &missed.fields()[FIELD];
    assert!(item["layer"].is_null() && item["selector"].is_null());
    assert_eq!(item.as_object().map(Map::len), Some(4));
    assert_eq!(
        fields(&f),
        json!({"chainHit":{"layer":0,"selector":"{ id=\"a\" }","pass":1,"outcome":"failed"}})
    );
    assert_eq!(
        [Ended::Hit(h).outcome(), missed.outcome(), f.outcome()],
        ["hit", "missed", "failed"]
    );
}

#[test]
fn a_run_s_chains_are_listed_with_their_steps() {
    let (h, f) = three();
    let listed_ = Value::Object(listed(&[
        (2, Ended::Hit(h)),
        (3, Ended::Missed { passes: 1 }),
        (4, f),
    ]));
    assert_eq!(
        listed_,
        json!({"chainHit":[
            {"step":2,"layer":1,"selector":"{ id=\"b\" }","pass":3,"outcome":"hit"},
            {"step":3,"layer":null,"selector":null,"pass":1,"outcome":"missed"},
            {"step":4,"layer":0,"selector":"{ id=\"a\" }","pass":1,"outcome":"failed"}
        ]})
    );
    let items = listed_[FIELD].as_array().expect("list");
    let with_outcome = items.iter().filter(|i| i.get("outcome").is_some()).count();
    assert_eq!((items.len(), with_outcome), (3, 3));
    assert_eq!(Value::Object(listed(&[])), json!({"chainHit": []}));
}

#[test]
fn a_console_line_says_each_end() {
    let (h, f) = three();
    assert_eq!(
        [
            Ended::Hit(h).line(),
            Ended::Missed { passes: 11 }.line(),
            Ended::Missed { passes: 1 }.line(),
            f.line(),
        ],
        [
            "chainHit: fallback[1] { id=\"b\" }, pass 3",
            "chainHit: no layer after 11 passes",
            "chainHit: no layer after 1 pass",
            "chainHit: failed at fallback[0] { id=\"a\" }, pass 1",
        ]
    );
}
