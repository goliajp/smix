//! `POST /window-size` — an app's desktop window set to a size in dp;
//! `POST /window-bounds` — where that window sits on the display.

use serde::{Deserialize, Serialize};
use smix_input::{WindowBounds, WindowSize};

use crate::{HttpRunnerClient, RunnerTransportError};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Req<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    package: Option<&'a str>,
    width_dp: u32,
    height_dp: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    #[serde(default)]
    ok: Option<bool>,
    width_dp: u32,
    height_dp: u32,
    #[serde(default)]
    previous: Option<Previous>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Previous {
    width_dp: u32,
    height_dp: u32,
    same_bounds: bool,
}

/// What the runner read of a window it resized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resized {
    /// The size at the last look.
    pub got: WindowSize,
    /// The runner's own comparison, made in pixels: whether the window
    /// stayed at the size it set. `None` from a runner that does not say.
    pub same_px: Option<bool>,
    /// The window at the look before the last; `None` where that look read
    /// none, or from a runner that does not say.
    pub previous: Option<Earlier>,
}

/// A window at the look before the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Earlier {
    /// Its size.
    pub size: WindowSize,
    /// Whether its bounds, in pixels, were the last look's.
    pub same_bounds: bool,
}

#[derive(Serialize)]
struct Which<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    package: Option<&'a str>,
}

impl HttpRunnerClient {
    /// `POST /window-bounds` — where the desktop window of `app` (the app
    /// in front when `None`) sits, in px, and the display's size. Only the
    /// Android runner serves it; an app with no window, or one that fills
    /// the display, is refused with the runner's reason.
    pub async fn window_bounds(
        &self,
        app: Option<&str>,
    ) -> Result<WindowBounds, RunnerTransportError> {
        self.json_post_within(
            "/window-bounds",
            &Which { package: app },
            None,
            crate::route_limits::wait_for_request(
                "/window-bounds",
                std::time::Duration::ZERO,
                self.auto_activate,
            )?,
        )
        .await
    }

    /// `POST /window-size` — resize the window of `app` (the app in front
    /// when `None`) and read back the size it then has. Only the Android
    /// runner serves it. A window that reads back at another size is an
    /// answer, not an error: the caller compares. A window that cannot be
    /// resized (none, fullscreen, too large, below the system's smallest)
    /// is refused with the runner's reason.
    pub async fn window_size(
        &self,
        app: Option<&str>,
        size: WindowSize,
    ) -> Result<WindowSize, RunnerTransportError> {
        self.window_size_judged(app, size)
            .await
            .map(|read| read.got)
    }

    /// [`Self::window_size`], with the runner's own comparison (`ok`), made
    /// in pixels, so two sizes that round to the same dp can still differ,
    /// and what it read at the look before the last.
    pub async fn window_size_judged(
        &self,
        app: Option<&str>,
        size: WindowSize,
    ) -> Result<Resized, RunnerTransportError> {
        let a: Answer = self
            .json_post_within(
                "/window-size",
                &Req {
                    package: app,
                    width_dp: size.width_dp,
                    height_dp: size.height_dp,
                },
                None,
                crate::route_limits::wait_for_request(
                    "/window-size",
                    std::time::Duration::ZERO,
                    self.auto_activate,
                )?,
            )
            .await?;
        let size = |width_dp, height_dp| WindowSize {
            width_dp,
            height_dp,
        };
        Ok(Resized {
            got: size(a.width_dp, a.height_dp),
            same_px: a.ok,
            previous: a.previous.map(|p| Earlier {
                size: size(p.width_dp, p.height_dp),
                same_bounds: p.same_bounds,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_is_the_one_the_android_runner_reads() {
        let v = serde_json::to_value(Req {
            package: Some("a.b"),
            width_dp: 1024,
            height_dp: 768,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({"package": "a.b", "widthDp": 1024, "heightDp": 768})
        );
        let v = serde_json::to_value(Req {
            package: None,
            width_dp: 1,
            height_dp: 2,
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({"widthDp": 1, "heightDp": 2}));
    }

    #[test]
    fn the_bounds_are_read_from_the_android_runners_answer() {
        let b: WindowBounds = serde_json::from_str(
            r#"{"ok":true,"package":"a.b","left":1000,"top":464,"right":2678,"bottom":2000,"displayWidth":3840,"displayHeight":2160}"#,
        )
        .unwrap();
        assert_eq!(
            b,
            WindowBounds {
                left: 1000,
                top: 464,
                right: 2678,
                bottom: 2000,
                display_width: 3840,
                display_height: 2160,
            }
        );
        assert_eq!(
            serde_json::to_value(Which { package: None }).unwrap(),
            serde_json::json!({})
        );
    }

    #[test]
    fn the_answer_is_the_size_read_back() {
        let a: Answer =
            serde_json::from_str(r#"{"ok":false,"widthDp":220,"heightDp":220,"package":"a.b"}"#)
                .unwrap();
        assert_eq!((a.width_dp, a.height_dp), (220, 220));
    }
}
