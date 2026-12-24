//! What the silent stand-in was asked to tap, and the touches it delivered.

use super::SilentMockApp;
use smix_sdk::{ExpectationFailure, Selector};
use std::time::Duration;

/// One tap asked for: `by_id` is a tap by id, else by selector.
#[derive(Debug, Clone)]
pub(crate) struct Tapped {
    pub(crate) by_id: bool,
    pub(crate) target: String,
    pub(crate) look_for: Duration,
    pub(crate) at: tokio::time::Instant,
}

/// One touch delivered: what it was asked of, and where on `screen` it
/// lands, in the tree's points, when that is known.
#[derive(Debug, Clone)]
pub(crate) struct Touch {
    pub(crate) how: &'static str,
    pub(crate) target: String,
    pub(crate) lands: Option<(f64, f64)>,
}

/// Whether a touch asked for is carried out.
type Asked = Result<(), ExpectationFailure>;

impl SilentMockApp {
    async fn refused(&self, look_for: Duration) -> Asked {
        let Some(refusal) = &self.refuses else {
            return Ok(());
        };
        if self.touches.lock().unwrap().len() < self.refuses_after {
            return Ok(());
        }
        if self.looks_it_out {
            tokio::time::sleep(look_for).await;
        }
        Err(refusal.clone())
    }

    pub(super) async fn looked(&self, how: &'static str, look_for: Duration) -> Asked {
        self.looks.lock().unwrap().push((how, look_for));
        self.refused(look_for).await
    }

    pub(super) async fn tapped(&self, by_id: bool, target: String, look_for: Duration) -> Asked {
        self.taps.lock().unwrap().push(Tapped {
            by_id,
            target,
            look_for,
            at: tokio::time::Instant::now(),
        });
        self.refused(look_for).await
    }

    /// `selector`'s node on `screen`.
    pub(super) fn node_of(&self, selector: &Selector) -> Option<smix_sdk::A11yNode> {
        let screen = self.screen.as_ref()?;
        smix_selector_resolver::resolve_selector(screen, selector).cloned()
    }

    /// A touch on what `selector` names, landing at its centre.
    pub(super) fn touched(&self, how: &'static str, selector: &Selector) {
        let lands = self
            .node_of(selector)
            .map(|n| (n.bounds.x + n.bounds.w / 2.0, n.bounds.y + n.bounds.h / 2.0));
        self.deliver(how, smix_sdk::describe_selector(selector), lands);
    }

    /// A touch at a point given as fractions of the screen.
    pub(super) fn touched_at(&self, how: &'static str, nx: f64, ny: f64) {
        let lands = self
            .screen
            .as_ref()
            .map(|s| (s.bounds.x + nx * s.bounds.w, s.bounds.y + ny * s.bounds.h));
        self.deliver(how, format!("({nx}, {ny})"), lands);
    }

    fn deliver(&self, how: &'static str, target: String, lands: Option<(f64, f64)>) {
        self.touches
            .lock()
            .unwrap()
            .push(Touch { how, target, lands });
    }
}

pub(super) fn not_found(id: &str) -> ExpectationFailure {
    ExpectationFailure::new(smix_sdk::FailureInit {
        code: Some(smix_sdk::FailureCode::ElementNotFound),
        message: format!("tap_by_id: element not found — id=\"{id}\""),
        ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::ElementNotFound.usual_cause())
    })
    .sent_no_touch(smix_sdk::WhyUntouched::NotThere)
}

/// A tap whose touch went to something else, as the driver says it.
pub(super) fn missed(target: &str) -> ExpectationFailure {
    let mut missed = ExpectationFailure::new(smix_sdk::FailureInit {
        code: Some(smix_sdk::FailureCode::TapMissed),
        message: format!("tap: the touch landed beside {target}"),
        ..smix_sdk::FailureInit::caused_by(smix_sdk::FailureCode::TapMissed.usual_cause())
    });
    missed.read = Some(smix_runner_wire::ReadValue::flag(false));
    missed
}

/// A press of `duration` caught by one frame during it.
pub(super) fn press_capture(duration: Duration) -> smix_sdk::PressCapture {
    smix_sdk::PressCapture {
        timing: smix_driver::PressTiming {
            sent_ms: 1_000,
            received_ms: 1_400 + duration.as_millis() as u64,
            latest_down_offset_ms: 300,
            earliest_up_offset_ms: 300 + duration.as_millis() as u64,
            handler_wall_ms: 400 + duration.as_millis() as u64,
        },
        frames: vec![smix_sdk::PressFrame {
            span: smix_driver::CaptureSpan {
                start_ms: 1_400,
                end_ms: 1_630,
            },
            placement: smix_driver::FramePlacement::DuringPress,
            png: b"\x89PNG\r\n\x1a\n".to_vec(),
        }],
        capture_stopped: None,
    }
}

/// A screen holding `ids`, one under the other.
pub(crate) fn a_screen_of(ids: &[&str]) -> smix_sdk::A11yNode {
    let node = |raw: &str, id: &str, y: usize, h: usize, children: Vec<serde_json::Value>| {
        serde_json::json!({
            "rawType": raw, "identifier": id, "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0, "y": y, "w": 390, "h": h}, "children": children
        })
    };
    let buttons = ids
        .iter()
        .enumerate()
        .map(|(i, id)| node("button", id, 100 + 60 * i, 40, vec![]))
        .collect();
    serde_json::from_value(node("application", "", 0, 844, buttons)).expect("a tree")
}
