//! The parts of the MCP server worth testing on their own.
//!
//! The binary wires these into an `rmcp` router and talks stdio; what lives
//! here is the translation between what an agent writes and what the SDK
//! takes.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

/// The tools that do to a phone what its owner is asked about, each with the
/// control action it is asked for. A tool in here has a test that calls it on
/// a phone not opted in and sees it refused.
pub const ASKING_TOOLS: &[(&str, &str)] = &[("smix_clear_app_data", "clear_app_sandbox")];

pub mod bounded;
pub mod chain_look;
pub mod device_hold;
pub mod devices;
pub mod idle;
pub mod key_report;
pub mod read_back;
mod selector_params;
pub mod session;
mod swipe;
pub mod tap_report;
pub mod timeout;

pub use selector_params::{SelectorParams, chain_of, ocr_locales_of, ocr_text_of, point_of};
pub use session::{
    Bound, KeptOff, Released, Route, SessionState, Target, UNBOUND_HINT, app_for,
    diagnostic_refused, in_nobody_s_scope, may_reach, needs_the_session_of, release_route,
    resolve_use, session_state_report, use_may_start, use_needs_a_bundle,
};
pub use swipe::{direction_of, swipe_path, swipe_refused};
