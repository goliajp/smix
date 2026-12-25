//! Reads are counted on a paused clock, where a read takes no time and a
//! pause is exactly what the budget asks for. The schedule follows from
//! `Budget`: a look is the last when it began at or after the bound, and
//! looks are 100 ms apart for the first second, 300 ms apart after. So a
//! bound of 1000 ms looks at 0, 100, ..., 900 and 1000 ms (11 looks, the
//! one at 1000 being the first that began at the bound), and a bound of
//! 1500 ms adds 1300 and 1600 ms to those (13 looks).

use super::*;
use smix_runner_client::OcrFrame;
use smix_selector::Modifiers;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::time::Instant;

const NEVER: usize = usize::MAX;

/// A screen 1000 by 1000 whose element `a` is there from read `a_from`
/// on, 100 further right at every read, and `b` from read `b_from` on;
/// text recognition finds `ocr_text` from its call `ocr_from` on.
struct Screen {
    a_from: usize,
    b_from: usize,
    ocr_from: usize,
    /// From its call `ocr_twice.0` up to `ocr_twice.1` the text is there
    /// in two places.
    ocr_twice: (usize, usize),
    reads: AtomicUsize,
    ocr_calls: AtomicUsize,
}

impl Screen {
    fn new(a_from: usize, b_from: usize, ocr_from: usize) -> Self {
        Self {
            a_from,
            b_from,
            ocr_from,
            ocr_twice: (NEVER, NEVER),
            reads: AtomicUsize::new(0),
            ocr_calls: AtomicUsize::new(0),
        }
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn ocr_calls(&self) -> usize {
        self.ocr_calls.load(Ordering::SeqCst)
    }
}

fn node(id: &str, x: f64) -> serde_json::Value {
    serde_json::json!({
        "rawType": "button", "identifier": id,
        "bounds": { "x": x, "y": 400, "w": 100, "h": 100 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

#[async_trait]
impl Places for Screen {
    async fn tree(&self) -> Result<A11yNode, ExpectationFailure> {
        let n = self.reads.fetch_add(1, Ordering::SeqCst) + 1;
        let mut children = Vec::new();
        if n >= self.a_from {
            children.push(node("a", 100.0 * n as f64));
        }
        if n >= self.b_from {
            children.push(node("b", 0.0));
        }
        Ok(serde_json::from_value(serde_json::json!({
            "rawType": "application",
            "bounds": { "x": 0, "y": 0, "w": 1000, "h": 1000 },
            "enabled": true, "selected": false, "hasFocus": false, "visible": true,
            "children": children,
        }))
        .expect("a tree"))
    }
    async fn text_by_ocr(
        &self,
        _text: &str,
        _locales: &[String],
    ) -> Result<OcrRead, ExpectationFailure> {
        let n = self.ocr_calls.fetch_add(1, Ordering::SeqCst) + 1;
        let at = |ny| OcrFrame {
            nx: 0.2,
            ny,
            w: 0.2,
            h: 0.1,
        };
        Ok(if (self.ocr_twice.0..self.ocr_twice.1).contains(&n) {
            vec![at(0.7), at(0.3)].into()
        } else {
            (n >= self.ocr_from).then(|| at(0.3)).into()
        })
    }
}

fn id(id: &str) -> Selector {
    Selector::Id {
        id: id.into(),
        modifiers: Modifiers::default(),
    }
}

fn ocr(text: &str) -> Selector {
    serde_json::from_value(serde_json::json!({ "ocrText": text })).expect("an ocrText selector")
}

fn anchored(dx: f64, dy: f64) -> Selector {
    Selector::AnchorRelative {
        anchor: Box::new(id("a")),
        dx,
        dy,
    }
}

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[tokio::test(start_paused = true)]
async fn a_zero_bound_is_one_look() {
    let s = Screen::new(3, NEVER, NEVER);
    let e = locate_for(&s, &id("a"), Duration::ZERO).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{e:?}");
    assert_eq!(s.reads(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_target_that_comes_at_the_third_read_is_found_at_200_ms() {
    let s = Screen::new(3, NEVER, NEVER);
    let t0 = Instant::now();
    let at = locate_for(&s, &id("a"), ms(1000)).await.expect("found");
    assert_eq!(s.reads(), 3);
    assert_eq!(t0.elapsed(), ms(200));
    assert_eq!(at, (0.35, 0.45));
}

#[tokio::test(start_paused = true)]
async fn a_bound_of_1000_ms_is_11_looks() {
    let s = Screen::new(NEVER, NEVER, NEVER);
    let e = locate_for(&s, &id("a"), ms(1000)).await.unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound, "{e:?}");
    assert_eq!(e.message, "element not found: { id=\"a\" }");
    assert_eq!(s.reads(), 11);
}

#[tokio::test(start_paused = true)]
async fn a_bound_of_1500_ms_is_13_looks_the_last_two_300_ms_apart() {
    let s = Screen::new(NEVER, NEVER, NEVER);
    let t0 = Instant::now();
    locate_for(&s, &id("a"), ms(1500)).await.unwrap_err();
    assert_eq!(s.reads(), 13);
    assert_eq!(t0.elapsed(), ms(1600));
}

#[tokio::test(start_paused = true)]
async fn two_targets_share_one_read_a_pass_and_come_from_the_same_read() {
    let s = Screen::new(1, 3, NEVER);
    let [from, to] = locate_all_for(&s, [&id("a"), &id("b")], ms(1000))
        .await
        .expect("both found");
    assert_eq!(s.reads(), 3);
    // `a` is 100 further right at every read: this is where read 3 put it
    assert_eq!(from, (0.35, 0.45));
    assert_eq!(to, (0.05, 0.45));
}

#[tokio::test(start_paused = true)]
async fn an_ocr_target_is_read_once_a_pass_and_never_from_the_tree() {
    let s = Screen::new(NEVER, NEVER, NEVER);
    let e = locate_for(&s, &ocr("Go"), ms(1000)).await.unwrap_err();
    assert_eq!(e.message, "OCR found no text matching \"Go\" on screen");
    assert_eq!((s.ocr_calls(), s.reads()), (11, 0));
    let s = Screen::new(NEVER, NEVER, 2);
    let at = locate_for(&s, &ocr("Go"), ms(1000)).await.expect("read");
    assert_eq!((s.ocr_calls(), s.reads()), (2, 0));
    assert!(
        (at.0 - 0.3).abs() < 1e-9 && (at.1 - 0.35).abs() < 1e-9,
        "{at:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_point_is_itself_and_reads_nothing() {
    let s = Screen::new(NEVER, NEVER, NEVER);
    let at = locate_for(&s, &Selector::Point { nx: 0.2, ny: 0.7 }, ms(1000))
        .await
        .expect("a point");
    assert_eq!(at, (0.2, 0.7));
    assert_eq!((s.reads(), s.ocr_calls()), (0, 0));
}

#[tokio::test(start_paused = true)]
async fn a_chain_is_refused_before_anything_is_read() {
    let s = Screen::new(1, 1, 1);
    let chain: Selector =
        serde_json::from_value(serde_json::json!({ "fallback": [{ "id": "a" }, { "id": "b" }] }))
            .expect("a chain");
    let e = locate_all_for(&s, [&id("a"), &chain], ms(1000))
        .await
        .unwrap_err();
    assert_eq!(e.which, 1);
    assert_eq!(e.failure.code, FailureCode::DriverError);
    assert_eq!(
        e.failure.message,
        format!(
            "{} is a fallback chain, and this needs one place: name one element or point",
            describe_selector(&chain)
        )
    );
    assert_eq!((s.reads(), s.ocr_calls()), (0, 0));
}

#[tokio::test(start_paused = true)]
async fn the_target_not_there_is_named_by_its_place() {
    let s = Screen::new(1, NEVER, NEVER);
    let e = locate_all_for(&s, [&id("a"), &id("b")], Duration::ZERO)
        .await
        .unwrap_err();
    assert_eq!(e.which, 1);
    assert_eq!(e.failure.message, "element not found: { id=\"b\" }");
}

#[tokio::test(start_paused = true)]
async fn an_anchored_point_off_the_screen_ends_the_looking_at_once() {
    let s = Screen::new(1, NEVER, NEVER);
    let t0 = Instant::now();
    let e = locate_for(&s, &anchored(0.0, 2.0), ms(1000))
        .await
        .unwrap_err();
    assert_eq!(s.reads(), 1);
    assert_eq!(t0.elapsed(), Duration::ZERO);
    assert_eq!(e.code, FailureCode::NotVisible, "{e:?}");
    assert!(
        e.message.starts_with("anchored: the anchor's centre is at"),
        "{}",
        e.message
    );
}

#[tokio::test(start_paused = true)]
async fn an_anchored_point_is_waited_for_and_moved_from_the_anchor() {
    let s = Screen::new(3, NEVER, NEVER);
    let (nx, ny) = locate_for(&s, &anchored(0.1, -0.2), ms(1000))
        .await
        .expect("found");
    assert_eq!(s.reads(), 3);
    assert!(
        (nx - 0.45).abs() < 1e-9 && (ny - 0.25).abs() < 1e-9,
        "{nx} {ny}"
    );
}

#[tokio::test(start_paused = true)]
async fn an_anchor_never_there_names_the_anchor() {
    let s = Screen::new(NEVER, NEVER, NEVER);
    let e = locate_for(&s, &anchored(0.0, 0.1), Duration::ZERO)
        .await
        .unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert_eq!(e.message, "anchor not found ({ id=\"a\" })");
}

/// `a` moves 100 to the right at every read, so by the eleventh it is off a
/// screen 1000 wide.
#[tokio::test(start_paused = true)]
async fn an_anchor_off_the_screen_is_not_said_to_be_missing() {
    let s = Screen::new(11, NEVER, NEVER);
    let e = locate_for(&s, &anchored(0.0, 0.1), ms(1000))
        .await
        .unwrap_err();
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert_eq!(e.message, "anchor off the screen ({ id=\"a\" })");
    assert_eq!(e.untouched.map(|u| u.why), Some(WhyUntouched::OffScreen));
    assert!(e.hint.unwrap_or_default().contains("scroll"));
}

#[tokio::test(start_paused = true)]
async fn a_text_in_two_places_is_refused_with_both_named() {
    let mut s = Screen::new(NEVER, NEVER, NEVER);
    s.ocr_twice = (1, NEVER);
    let e = locate_for(&s, &ocr("Save"), ms(0)).await.unwrap_err();
    assert_eq!(e.code, FailureCode::Ambiguous);
    assert_eq!(
        e.message,
        "OCR read \"Save\" in 2 places on screen, centred at (0.300, 0.350), (0.300, 0.750), \
         and this needs one"
    );
}

/// One of the two can be on its way off the screen, so the looking goes on.
#[tokio::test(start_paused = true)]
async fn a_text_in_two_places_that_becomes_one_is_that_one() {
    let mut s = Screen::new(NEVER, NEVER, 3);
    s.ocr_twice = (1, 3);
    let at = locate_for(&s, &ocr("Save"), ms(1000)).await.expect("one");
    assert!(
        (at.0 - 0.3).abs() < 1e-9 && (at.1 - 0.35).abs() < 1e-9,
        "{at:?}"
    );
    assert_eq!(s.ocr_calls(), 3);
}

/// Whether a text is there is answered by the first look that reads it,
/// twice as well as once.
#[tokio::test(start_paused = true)]
async fn a_text_in_two_places_is_seen_at_the_first_look() {
    let mut s = Screen::new(NEVER, NEVER, NEVER);
    s.ocr_twice = (1, NEVER);
    assert!(
        crate::ocr::text_seen_for(&s, "Save", &[], ms(1000))
            .await
            .expect("read")
    );
    assert_eq!(s.ocr_calls(), 1);
    let none = Screen::new(NEVER, NEVER, NEVER);
    assert!(
        !crate::ocr::text_seen_for(&none, "Save", &[], ms(1000))
            .await
            .expect("read")
    );
    assert_eq!(none.ocr_calls(), 11);
}
