#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! smix-screen — A11yNode + Rect + Bounds + Role types + visibility
//! primitives (stone).
//!
//! # Scope
//!
//! - Pure types (`Rect`, `Bounds`, `Role`, `A11yNode`) with serde wire
//!   compatibility (camelCase JSON, matching the existing Swift-side
//!   SmixRunnerCore `/tree` route shape).
//! - Pure functions (`is_visible_enough`, `visible_area`) that the
//!   selector resolver consumes. No I/O — protocol parsing and types only.
//!
//! # Visibility semantics
//!
//! - `b.w <= 0 || b.h <= 0` → invisible (zero-bounds early reject)
//! - `root.w <= 0 || root.h <= 0` → conservative pass (unknown root)
//! - Otherwise → any non-empty rectangle intersection with `tree.bounds`

#![doc(html_root_url = "https://docs.smix.dev/smix-screen")]

mod probe_wire;
pub use probe_wire::probe_tree_to_a11y;
mod bounds;
pub use bounds::{Movement, bounds_moved, rect_in_points};
mod whole_screen;
pub use whole_screen::beside_other_windows;
mod scroll_clip;
pub use scroll_clip::clip_to_scrollers;
mod facts;
mod reading;
pub use reading::{Reading, application_windows, reading_of, unread_note, windows_line};
mod summaries;
pub use facts::{ScreenFacts, screen_facts};
pub use summaries::collect_visible_summaries_with;

mod describe;
mod node;
mod text_input;
pub use text_input::{field_value, is_text_field};
mod visibility;

pub use describe::{
    DEFAULT_VISIBLE_LIMIT, ElementSummary, ScreenDescription, collect_visible_summaries,
    is_keyboard, subtree_len, summarize_node,
};
use describe::{has_identity, in_window_order};
use node::BULLET;
pub use node::{
    A11yNode, Bounds, Rect, Role, WindowInfo, WindowKind, derive_roles_recursive, masked,
    role_from_raw_type,
};
use visibility::modal_index;
pub use visibility::{is_visible_enough, shown_fraction, visible_area};

#[cfg(test)]
mod keyboard_collapse_tests;
#[cfg(test)]
mod probe_conversion_guards;
#[cfg(test)]
mod reading_tests;
#[cfg(test)]
mod screen_facts_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod what_the_probe_says_about_a_node;
