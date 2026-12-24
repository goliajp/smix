//! smix-adapter-maestro — Maestro YAML adapter for smix.
//!
//! Parses Maestro test flow YAML and translates each [`Step`] into a
//! `smix-sdk` action call. See `README.md` for the design rationale.
//!
//! [`parse_flow_yaml`] does single-file parsing; [`parse_flow_file`]
//! adds recursive `runFlow` expansion with cycle detection.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

// the flow tests' stand-in app names this crate as an outside crate does
#[cfg(test)]
extern crate self as smix_adapter_maestro;

use serde::{Deserialize, Serialize};
use smix_selector::Selector;
use std::path::PathBuf;

mod animations;
mod annotate_bridge;
mod app_log;
mod apps_config;
mod drag;
mod emitter;
mod entry;
mod expr;
mod hover;
mod junit;
mod mouse;
mod opt_in;
mod output;
mod parser;
mod phone_gate;
mod pinch;
mod placed;
mod popup_tap;
mod preview;
mod retired;
mod runtime;
pub mod selector_support;
pub mod send_push;
mod stays;
mod stillness;
mod timing;
mod until_effect;
mod watch;
mod window_size;

pub use emitter::{EmitError, emit_flow_yaml};

pub use entry::{
    FlowArgs, FlowOutcome, FlowPlatform, OutputFormat, Registration, StoppedAt, parse_error_exit,
    registered_device, run_flow, run_flow_code, run_flow_outcome, unstarted_report,
};
pub use opt_in::refuse_without_opt_in;

pub use junit::{junit_document, junit_not_run};

pub use apps_config::{
    AndroidApp, AppEntry, AppsConfig, IosApp, ResolveError, ResolvedApp, resolve_app_into_flow,
};

pub(crate) use expr::{
    Context as ExprContext, Evaluated, Read, defined, parse_and_eval as expr_eval,
};

/// The yaml expression engine's `Value` type. Callers use it to build
/// the output store passed to `Adapter::with_output`. The exposed
/// surface is a stable subset (Null / Bool / Number / String).
pub use expr::Value as ExprValue;

#[doc(hidden)]
pub use parser::dispatched_verbs;
pub use parser::{
    parse_flow_file, parse_flow_yaml, set_ai_assertions_override, set_auto_ocr_fallback_override,
    text_to_pattern, visible_to_selector,
};
pub use runtime::{
    Adapter, AppLike, RunError, RunReport, RunStepReport, StepDebugRecord, UntouchedTarget,
};
pub use stays::{Condition, Shown, ShownBound, Span};
pub use timing::{RunTiming, SettingReadBack, StepRead, StepTiming};

mod annotation;
pub use annotation::*;
mod flow_types;
pub use flow_types::*;

mod step;
mod step_args;
pub use step::Step;
pub use step_args::*;

/// Completion-signal wait strategy for [`Step::ResetAppData`].
///
/// Re-exported from `smix-sdk`, where the canonical definition lives
/// because the `App` impl consumes it.
pub use smix_sdk::ResetAppDataWaitFor;

/// A region `assertScreenshot` leaves out of its comparison, as shares
/// (0..1) of the captured frame. smix's own key — maestro's
/// `assertScreenshot` has `cropOn` instead, which smix refuses by name.
///
/// The SDK's [`smix_sdk::ScreenMask`] under the name this crate has always
/// used: one type for one thing, so the region the parser reads is the
/// region the comparison applies.
pub use smix_sdk::ScreenMask as MaskRegion;

mod scroll_until_serde;

/// Reading back what `smix run --junit` writes.
///
/// Beside the writer on purpose. Three host adapters read this — an XCTest
/// helper, a JUnit rule, and whatever comes next — and a shape that drifts
/// on the writing side has to break the reader in the same commit, not in
/// somebody else's repository a release later.
///
/// Deliberately not an XML library: this is our own document, its shape is
/// ours to keep, and the two host languages each need a reader small enough
/// to be written twice more without a dependency.
pub mod report;
