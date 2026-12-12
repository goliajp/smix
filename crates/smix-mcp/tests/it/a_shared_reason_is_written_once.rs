//! The reasons the command line gives for a swipe, a drag and a key are
//! handed on here, not written a second time.
//!
//! Looking for `const DRAG:` passed a `static`, and the same sentence
//! under another name. The sentences themselves are looked for instead:
//! none of them is a string of its own in this crate's shipping source,
//! however the string is broken over lines. A tool's description that
//! says the sentence within a longer one is not a second definition and
//! passes; so does a sentence put together from parts (`concat!`,
//! `format!`) or reworded, which no text check sees.

use super::source_tree;
use smix_input::unread::{DRAG, PRESS_KEY, SWIPE};

/// `text` with each string's line continuation taken out, as the
/// compiler reads it: the backslash, the line end, and the indentation.
fn continued(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\\\n") {
        out.push_str(&rest[..at]);
        rest = rest[at + 2..].trim_start();
    }
    out.push_str(rest);
    out
}

#[test]
fn a_string_continued_over_lines_reads_as_one() {
    assert_eq!(continued("a \\\n     b\nc"), "a b\nc");
}

#[test]
fn the_reasons_shared_with_the_command_line_are_written_nowhere_here() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = source_tree::files(&src_dir, "rs");
    // 18 with the chain's walk (bounded.rs) and its one look (chain_look.rs)
    assert_eq!(src.len(), 18, "source files read");
    let mut walked = 0;
    for sentence in [DRAG, PRESS_KEY, SWIPE] {
        assert!(sentence.len() >= 30, "too short to look for: {sentence:?}");
        for (path, text) in &src {
            let shipping = text.split("#[cfg(test)]").next().expect("the first part");
            assert!(
                !continued(shipping).contains(&format!("\"{sentence}\"")),
                "{} writes a reason itself, apart from the sentence `smix` gives: {sentence:?}",
                path.display()
            );
        }
        walked += 1;
    }
    assert_eq!(walked, 3);
    let handed_on: usize = src
        .iter()
        .map(|(_, text)| {
            text.matches("pub use smix_input::unread::{DRAG, PRESS_KEY, SWIPE};")
                .count()
        })
        .sum();
    assert_eq!(
        handed_on, 1,
        "the three reasons are handed on from the crate both surfaces read"
    );
}
