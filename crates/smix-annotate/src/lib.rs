//! smix-annotate — screenshot annotation.
//!
//! Compose circle / arrow / text / box / line primitives onto a PNG,
//! then emit compressed output.
//!
//! # Quick tour
//!
//! ```rust,ignore
//! use smix_annotate::{Annotator, Annotation, Color, Position, Compression};
//!
//! let png = std::fs::read("input.png")?;
//! let out = Annotator::new(&png)?
//!     .add(Annotation::circle(Position::pixel(100, 100))
//!         .color(Color::RED)
//!         .radius(40))
//!     .compression(Compression::BALANCED)
//!     .render()?;
//! std::fs::write("output.png", out)?;
//! ```
//!
//! # Scope
//!
//! - 5 primitives: circle, arrow, text, box, line
//! - Position resolvers: absolute pixel + normalized (0..1)
//!   (selector-relative via a11y tree — wire lives in
//!   `smix-adapter-maestro` runtime, not in this crate; caller
//!   resolves selector → pixel before adding annotation)
//! - Named + hex + rgba color palette
//! - Compression 3 presets: fast, balanced, aggressive
//! - Text rendering via `ab_glyph`; bundled Inter + Noto Sans SC by
//!   default, overridable by the caller via `.font(bytes)`

use thiserror::Error;

pub mod color;
mod draw;
pub mod font;
mod spec;
pub use color::Color;
pub use draw::{Annotator, Compression};
pub use spec::{
    Annotation, ArrowBuilder, BoxBuilder, CircleBuilder, LineBuilder, Position, TextBuilder,
};

#[derive(Debug, Error)]
pub enum AnnotateError {
    #[error("decode input PNG: {0}")]
    Decode(#[from] image::ImageError),
    #[error("compress output PNG: {0}")]
    Compress(String),
    #[error("font load: {0}")]
    Font(String),
    /// Retired: the bundled fonts (Inter + Noto SC subset) cover text
    /// rendering out of the box, and consumers can still override with
    /// `.font(bytes)`. Retained for wire compat; no current code path
    /// produces it.
    #[error("text annotation without font — call `.font(bytes)` before `.render()`")]
    MissingFont,
}

#[cfg(test)]
mod tests;
