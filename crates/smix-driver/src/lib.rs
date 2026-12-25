//! smix-driver — the decide layer.
//!
//! Wraps [`HttpRunnerClient`] (sense + act IPC) with host-side resolve
//! dispatch. The default path is: SDK call → `driver.tap` → `tree()` →
//! `resolve_selector()` → centroid → `runner.tap_at_norm_coord()`
//! (Apple native event chain).
//!
//! # Failure model
//!
//! All methods return `Result<T, ExpectationFailure>` — AI-readable
//! rendering lives in `smix-error`.
//!
//! # Implicit wait
//!
//! `tap` includes a poll-and-retry loop: if the first
//! `resolve_selector` returns None, sleep 250 ms then re-fetch tree +
//! re-resolve, up to [`TargetLook::usual`] in total (`tap_for` takes the
//! caller's bound instead). Once a candidate is found we
//! tap **the same frame** to avoid a split-fetch race.

#![doc(html_root_url = "https://docs.smix.dev/smix-driver")]

use smix_error::FailureCode;
use smix_host_coord_resolver::{HostResolveError, resolve_to_norm_coord};
use smix_input::{KeyName, Pinch, SwipeDirection};
use smix_screen::{
    A11yNode, DEFAULT_VISIBLE_LIMIT, ScreenDescription, collect_visible_summaries, screen_facts,
};
use smix_selector::{Pattern, Selector, True, describe_selector};
use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};
use smix_selector_resolver::{
    ResolverContext, resolve_selector, resolve_selector_all, resolve_selector_compiled,
};
use std::time::Duration;
use tokio::time::{Instant, sleep};

mod orientation;
mod platform_refusal;
pub mod tv_swipe;
pub use orientation::{Orientation, Turn, turn_read};

pub use smix_runner_client::{
    Earlier, HttpRunnerClient, IncludeScope, NEVER_ANSWERED, OcrFrame, OcrRead, Resized,
    RunnerTransportError, SystemPopup, TapMode, TurnAnswer,
};
/// Which device a runner port actually reaches. Lives with the client
/// because that is the layer that opens the connection.
pub use smix_target::port_owner::{self, OwnerProbe};

use smix_runner_client::TouchVerdict;

/// How long a read that failed in transport is asked again (a runner still
/// starting, re-attaching): `find`'s `/find` and `/tree` reads and
/// `perceived_with_retry`'s `/tree`. Nothing else waits on it; a wait for a
/// target, a daemonProxy tap included, reads [`TargetLook::usual`].
const TRANSPORT_RETRY_FOR: Duration = Duration::from_millis(5000);

/// Driver wrapping `HttpRunnerClient` with host-side resolve dispatch.
///
/// Called `IosDriver` to make the platform explicit in the
/// cross-platform Driver trait architecture. The type alias
/// `pub type SimctlDriver = IosDriver` (in `lib.rs`) keeps existing
/// callers working without source edits.
pub struct IosDriver {
    runner: HttpRunnerClient,
    settle: settle::Settle,
    give_up_when_still: Option<Duration>,
    keys: ios_driver::keys::KeyPath,
}

/// Scripts the Android recogniser can read.
///
/// ML Kit's Latin package is what the Android runner ships, so a needle
/// in Chinese, Japanese, Korean or Cyrillic cannot be read there — and
/// asking for it produced "no matching text", which is a sentence about
/// the screen when the truth is about the recogniser. Invariant 9 #1 ③:
/// say what this device cannot do.
///
/// Pure, and by script rather than by tag, because `zh-Hans` and `zh` and
/// `zh-Hant-HK` are one answer.
#[must_use]
pub fn latin_script_only(locales: &[String]) -> Option<&str> {
    locales.iter().find_map(|l| {
        let tag = l.to_ascii_lowercase();
        [
            "zh", "ja", "ko", "ru", "uk", "bg", "sr", "el", "ar", "he", "hi", "th",
        ]
        .into_iter()
        .find(|p| tag == *p || tag.starts_with(&format!("{p}-")))
        .map(|_| l.as_str())
    })
}

/// What to look at when OCR read the screen and found no text that
/// matches: one sentence for a tap from the SDK and from a flow.
#[must_use]
pub fn ocr_miss_hint(platform: Platform) -> &'static str {
    match platform {
        Platform::Ios => {
            "Apple Vision OCR returned 0 matching observations; check spelling \
             / recognition language / surface contrast"
        }
        Platform::Android => {
            "ML Kit OCR returned 0 matching lines; it reads Latin script only, so \
             check spelling / surface contrast, or name the element from the \
             accessibility tree"
        }
    }
}

/// The recognition level every OCR caller asks for.
///
/// A literal in two places is a literal that will differ in one of them.
/// The SDK had it; the CLI would have been the second copy.
pub const OCR_RECOGNITION_LEVEL: &str = "accurate";

/// The locales to read with, when the caller named none.
///
/// Empty means "whatever the session is", and the session's answer is
/// English until something sets it. Callers pass their own list through
/// untouched.
#[must_use]
pub fn ocr_locales(given: &[String]) -> Vec<String> {
    if given.is_empty() {
        vec!["en".to_string()]
    } else {
        given.to_vec()
    }
}

// Preserve the original downstream import paths.
#[doc(hidden)]
pub use smix_selector::Modifiers as _ModifiersReexport;
#[doc(hidden)]
pub use smix_selector::match_text_compiled as _match_text_compiled_reexport;

// Cross-platform Driver trait + Android-ready architecture

pub mod absence;
mod aim;
pub mod anchored;
mod android;
mod android_aim;
mod android_field_tap;
mod android_input;
mod android_note_root;
mod android_notes;
mod android_point;
mod app_away;
pub mod binding;
pub mod chain;
mod cleared_first;
mod container_inputs;
mod field_first;
mod focus_moved;
mod focus_not_taken;
mod ios_space;
pub mod keyboard_left;
mod landing;
mod locate;
pub mod looked;
mod miss_target;
pub mod ocr;
pub mod phases;
mod point_settle;
mod point_tap;
pub mod poll;
mod system_ui;
pub(crate) use aim::{RunnerFrame, aim_in, element_not_found, hit_element, settle_reading};
pub use landing::{Aimed, ChainCoverage, landing_outcome, tap_landed_within, verdict_reader};
pub use locate::{
    NotThere, Places, locate_all_for, locate_for, locate_pinch_for, locate_tree_centre_for,
};
mod by_id_refused;
mod out_of_reach;
pub use out_of_reach::what_keeps_a_touch_off;
mod ios;
mod ios_point;
mod refusal_hint;
mod scroll_until;
pub mod settle;
mod shared_name;
pub use point_settle::{ScreenAtTouch, ScreenRegion};
pub mod still;
mod tapped_field;
mod target_look;
pub use target_look::TargetLook;
mod landed;
mod touch_aimed;
mod traits;
mod typed;
#[doc(hidden)]
pub use landed::landed;
pub use smix_runner_wire::bring_up;
pub use smix_runner_wire::typed::{
    ClearRead, Cleared, ClearedBy, FocusJudged, FocusNotJudged, Held, IdentifiedBy, TypedAsk,
    TypedRead,
};
pub use smix_runner_wire::{ReadOutcome, ReadValue};

pub use android::AndroidDriver;
pub use android_input::Entry;
pub use scroll_until::{DEFAULT_SCROLL_TIMEOUT, ScrollUntil, scroll_until};
/// What a scroll-until-visible asks of its target; part of [`ScrollUntil`].
pub use smix_host_coord_resolver::Reach;
pub use tapped_field::PlaceTap;
pub use traits::{Driver, Platform, crown_turn_check};
mod act_outcome;
mod press_timing;
mod transport_cause;
mod transport_failure;
pub use act_outcome::*;
pub use press_timing::*;
pub use transport_cause::{
    no_runner_answered, runner_call_failure, the_runner_hung_up, transport_cause,
};
pub use transport_failure::*;
mod key_read;
pub mod key_route;
pub use ios_driver::key_asks::KeyAsks;
pub use ios_driver::keyboard_record::KeyboardRecord;
pub use ios_driver::keys::{AfterKey, HostKeys, KEYBOARD_STATE_ASKED_AGAIN_AFTER, KeyPressed};
pub use key_read::{BackPressed, KeyRead, press_key_read};
mod ios_driver {
    mod crown;
    mod input;
    pub(crate) mod key_asks;
    pub(crate) mod keyboard_record;
    pub(crate) mod keys;
    mod long_press;
    mod read;
    mod tap_mode;
    mod touch;
    mod turn;
    mod wait;
}

/// The bundle id this description was taken from, read off the a11y
/// tree's root identifier.
///
/// The runner writes the app it resolved into that identifier, so the
/// value is already on the wire; nothing new has to be fetched. An
/// empty identifier becomes `None` rather than `Some("")` — an empty
/// string is "I don't know" wearing the costume of "I know", and this
/// field was previously an unconditional empty string for exactly that
/// reason.
#[must_use]
pub fn front_app_of(tree: &A11yNode) -> Option<String> {
    tree.identifier
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Wall-clock milliseconds at capture. Milliseconds, matching the
/// field's documented unit — a seconds clock here would be wrong by
/// three orders of magnitude and still look plausible.
fn captured_at_unix_millis() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// Back-compat alias. `SimctlDriver` was renamed to `IosDriver` for
/// cross-platform naming; this alias keeps existing imports
/// `use smix_driver::SimctlDriver` compiling.
pub type SimctlDriver = IosDriver;

mod absent_route;

#[cfg(test)]
mod runner_resolvable_tests;

#[cfg(test)]
mod describe_meta_tests;

#[cfg(test)]
mod find_route_dispatch_tests;

#[cfg(test)]
mod wait_miss_hint_tests;
