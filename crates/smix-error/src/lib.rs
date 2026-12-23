#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

//! Shared failure codes, wire discriminators and text diagnostics.

mod cause;
mod codes;
mod discriminator;
mod distance;
mod redact;
pub use cause::Cause;
pub use codes::FailureCode;
pub use discriminator::False;
pub use distance::{edit_distance, similarity};
pub use redact::{
    MASK, fold_secret_case, mask as mask_secret, mask_declared_field, mask_declared_secret,
    mask_field, mask_typed, mask_what_is_left,
};

#[cfg(test)]
mod cause_tests;
#[cfg(test)]
mod vocabulary;
#[cfg(test)]
mod what_a_code_is_about;
