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
use crate::android_aim::{resolve_aimed, resolve_rect_with_implicit_wait};
use crate::android_input::{Entry, foreground_failure};
use crate::android_notes::dispatch_unsupported_err;
use crate::traits::{Driver, Platform};

mod control;
mod touch;
mod wait;

/// Android `Driver` impl. Wraps `HttpRunnerClient` connecting to the
/// Kotlin runner via adb-forwarded port (default 28080, configurable
/// via `AndroidDriver::new(port)`).
pub struct AndroidDriver {
    runner: HttpRunnerClient,
    /// Skip host-side focus resolution and type into whatever holds
    /// focus. Android has no runner-side dispatch switch to send —
    /// `/input-text` already types into the focused field — so the
    /// mode is honoured here, by not resolving.
    force_key_events: bool,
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
            force_key_events: false,
            settle: crate::settle::Settle::default(),
            give_up_when_still: None,
        }
    }

    pub fn runner(&self) -> &HttpRunnerClient {
        &self.runner
    }

    pub(crate) fn forces_key_events(&self) -> bool {
        self.force_key_events
    }

    pub(crate) fn settle(&self) -> crate::settle::Settle {
        self.settle
    }
}

/// A runner call that failed, named by the driver method that made it.
pub(crate) fn runner_failure(
    method: &str,
    e: smix_runner_client::RunnerTransportError,
) -> ExpectationFailure {
    ExpectationFailure::new(FailureInit {
        code: Some(FailureCode::DriverError),
        message: format!("AndroidDriver::{method}: {e}"),
        no_runner_answered: crate::no_runner_answered(&e),
        ..FailureInit::caused_by(crate::transport_cause(&e))
    })
}
