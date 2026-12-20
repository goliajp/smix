//! Android `Driver` impl.
//!
//! Wraps [`HttpRunnerClient`] talking to the Android-side Kotlin runner
//! (an APK running a KTOR HTTP server backed by UiAutomator2). The
//! runner is reached via `adb forward tcp:HOST tcp:DEVICE` so host-side
//! HTTP transport is identical to iOS.
//!
//! Each of the 26 sense+act methods either delegates transparently to
//! the runner where the wire shape is reusable, or returns an explicit
//! "endpoint not yet shipped" error — failures are visible, never
//! silent.
//!
//! End-to-end acceptance needs a Kotlin runner APK installed on a
//! booted emulator; the host side is unit-tested via `Box<dyn Driver>`
//! dyn-compatibility and platform=Android probes.

use async_trait::async_trait;
use std::time::Duration;

use smix_error::FailureCode;
use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_coord};
use smix_input::{Drag, KeyCombo, KeyName, Mouse, Pinch, SwipeDirection, WindowBounds, WindowSize};
use smix_runner_client::{HttpRunnerClient, IncludeScope, OcrFrame, SystemPopup, TapMode};
use smix_screen::{A11yNode, DEFAULT_VISIBLE_LIMIT, collect_visible_summaries, screen_facts};
use smix_selector::{Selector, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_selector_resolver::{resolve_selector, resolve_selector_all};

use crate::Orientation;
use crate::android_aim::resolve_aimed;
use crate::android_input::{Entry, foreground_failure};
use crate::android_notes::dispatch_unsupported_err;
use crate::traits::{Driver, Platform};

mod control;
mod ocr;
mod touch;
mod wait;

/// Android `Driver` impl. Wraps `HttpRunnerClient` connecting to the
/// Kotlin runner via adb-forwarded port (default 28080, configurable
/// via `AndroidDriver::new(port)`).
pub struct AndroidDriver {
    runner: HttpRunnerClient,
    settle: crate::settle::Settle,
    give_up_when_still: Option<Duration>,
}

impl AndroidDriver {
    /// The screen, and which reader it came from — the tree a selector act
    /// aims from, kept with its source so the landing is judged from the
    /// same one.
    pub(crate) async fn perceive(
        &self,
        include: Option<IncludeScope>,
    ) -> Result<smix_runner_client::PerceivedTree, ExpectationFailure> {
        self.told("tree", self.runner.get_tree(include).await).await
    }

    #[must_use]
    pub fn new(runner: HttpRunnerClient) -> Self {
        AndroidDriver {
            runner,
            settle: crate::settle::Settle::default(),
            give_up_when_still: None,
        }
    }

    pub fn runner(&self) -> &HttpRunnerClient {
        &self.runner
    }

    pub(crate) fn settle(&self) -> crate::settle::Settle {
        self.settle
    }

    /// Where on `tree` `selector` stands, viewport-normalized: what
    /// [`Driver::find_norm_coord`] answers from the tree it read. `None`
    /// when nothing resolved or the match has no frame on screen.
    ///
    /// # Errors
    /// `DRIVER_ERROR` when the tree's own frame is empty.
    pub fn norm_coord_on(
        tree: &A11yNode,
        selector: &Selector,
    ) -> Result<Option<(f64, f64)>, ExpectationFailure> {
        match resolve_to_norm_coord(tree, selector) {
            Ok(coord) => Ok(Some(coord)),
            Err(HostResolveError::NotFound | HostResolveError::EmptyMatchedFrame) => Ok(None),
            Err(HostResolveError::UnknownAppFrame) => Err(ExpectationFailure::new(FailureInit {
                code: Some(FailureCode::DriverError),
                message: "AndroidDriver::find_norm_coord: tree bounds w/h ≤ 0 (unknown app frame)"
                    .into(),
                ..FailureInit::caused_by(smix_error::Cause::Unknown)
            })),
            Err(HostResolveError::CentroidOutOfFrame { .. }) => Ok(None),
        }
    }
}

/// A runner call that failed, named by the driver method that made it.
pub(crate) fn runner_failure(
    method: &str,
    e: smix_runner_client::RunnerTransportError,
) -> ExpectationFailure {
    crate::runner_call_failure(format!("AndroidDriver::{method}: {e}"), None, &e)
}
