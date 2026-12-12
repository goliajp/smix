//! What one tree says about where an element is: the centre of what shows
//! of it, and a tree without an app frame as a failed read.

use super::*;
use smix_selector::Modifiers;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The same tree at every read, its reads counted.
struct Fixed {
    tree: serde_json::Value,
    reads: AtomicUsize,
}

impl Fixed {
    fn app(w: f64, children: Vec<serde_json::Value>) -> Self {
        Self {
            tree: serde_json::json!({
                "rawType": "application",
                "bounds": { "x": 0, "y": 0, "w": w, "h": 1000 },
                "enabled": true, "selected": false, "hasFocus": false, "visible": true,
                "children": children,
            }),
            reads: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl Places for Fixed {
    async fn tree(&self) -> Result<A11yNode, ExpectationFailure> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(serde_json::from_value(self.tree.clone()).expect("a tree"))
    }
    async fn text_by_ocr(
        &self,
        _text: &str,
        _locales: &[String],
    ) -> Result<Option<OcrFrame>, ExpectationFailure> {
        unreachable!("no target here is read by text recognition")
    }
}

/// A chip in a row that scrolls sideways: its frame runs past the app's
/// right edge, and the part that shows is x 900..1000.
fn cut_chip() -> serde_json::Value {
    serde_json::json!({
        "rawType": "button", "identifier": "chip",
        "bounds": { "x": 900, "y": 400, "w": 400, "h": 100 },
        "visibleBounds": { "x": 900, "y": 400, "w": 100, "h": 100 },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
    })
}

fn chip() -> Selector {
    Selector::Id {
        id: "chip".into(),
        modifiers: Modifiers::default(),
    }
}

#[tokio::test(start_paused = true)]
async fn an_element_cut_by_its_row_is_reached_at_the_centre_of_what_shows() {
    let s = Fixed::app(1000.0, vec![cut_chip()]);
    let (nx, ny) = locate_for(&s, &chip(), Duration::ZERO)
        .await
        .expect("the part that shows is on the screen");
    assert!(
        (nx - 0.95).abs() < 1e-9 && (ny - 0.45).abs() < 1e-9,
        "{nx} {ny}"
    );
    assert_eq!(s.reads.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_tree_without_an_app_frame_ends_the_looking_at_once() {
    let s = Fixed::app(0.0, vec![cut_chip()]);
    let t0 = tokio::time::Instant::now();
    let e = locate_for(&s, &chip(), Duration::from_millis(1000))
        .await
        .unwrap_err();
    assert_eq!(e.code, FailureCode::DriverError, "{e:?}");
    assert_eq!(e.cause, smix_error::Cause::Unknown, "{e:?}");
    assert_eq!(e.message, "locate: tree bounds w/h ≤ 0 (unknown app frame)");
    assert_eq!(s.reads.load(Ordering::SeqCst), 1);
    assert_eq!(t0.elapsed(), Duration::ZERO);
}
