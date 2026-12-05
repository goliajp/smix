#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! smix-error — ExpectationFailure + FailureCode + AI-readable
//! `to_prompt()` + `build_suggestions` (stone, cold path).
//!
//! `build_suggestions` behavior: threshold > 0.5, top 3, sort by score
//! descending → field (name > id > text) → DFS index ascending.
//!
//! # Why a separate stone
//!
//! The canonical failure type, in a leaf crate every layer can depend on;
//! `to_prompt()` is its AI-readable render.

#![doc(html_root_url = "https://docs.smix.dev/smix-error")]

mod codes;
mod failure;
mod redact;
mod render;
pub use codes::FailureCode;
pub use failure::{ExpectationFailure, FailureInit, False};
pub use redact::{MASK, mask as mask_secret};
mod suggest;
pub use suggest::{build_suggestions, edit_distance, similarity};

#[cfg(test)]
mod vocabulary;
#[cfg(test)]
mod what_a_code_is_about;
