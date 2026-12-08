//! `POST /scroll-screen` — one step of a bare scroll.

use serde::Serialize;
use smix_input::{ScreenScroll, SwipeDirection};

use crate::{HttpRunnerClient, OkEnvelope, RunnerTransportError};

/// The route a bare scroll goes out on; no swipe is sent here.
pub const SCROLL_SCREEN_ROUTE: &str = "/scroll-screen";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Req {
    direction: SwipeDirection,
    from_nx: f64,
    from_ny: f64,
    to_nx: f64,
    to_ny: f64,
}

impl From<&ScreenScroll> for Req {
    fn from(s: &ScreenScroll) -> Self {
        Req {
            direction: s.looking,
            from_nx: s.from.0,
            from_ny: s.from.1,
            to_nx: s.to.0,
            to_ny: s.to.1,
        }
    }
}

impl HttpRunnerClient {
    /// `POST /scroll-screen` — where the scroll looks and the finger path
    /// that goes there. A runner with a touch screen makes that path the
    /// way `/swipe-at-norm-coord` would; an Apple TV's presses the
    /// remote's arrow toward where the scroll looks.
    pub async fn scroll_screen(&self, scroll: &ScreenScroll) -> Result<(), RunnerTransportError> {
        let body: OkEnvelope = self
            .json_post(SCROLL_SCREEN_ROUTE, &Req::from(scroll), None)
            .await?;
        body.require_ok(SCROLL_SCREEN_ROUTE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_says_where_it_looks_and_carries_the_finger_s_path() {
        let v = serde_json::to_value(Req::from(&SwipeDirection::Down.screen_scroll())).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "direction": "down", "fromNx": 0.5, "fromNy": 0.7, "toNx": 0.5, "toNy": 0.3
            })
        );
    }
}
