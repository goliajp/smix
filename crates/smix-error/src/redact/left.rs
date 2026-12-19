//! The last look at a sentence that already went through the other masks.

use super::{DISTINCT, MASK, SHORTEST_PIECE, fold_secret_case};
use caseless::Caseless;

/// What a text cut short ends with.
const CUT: char = '…';

/// `text` with what the other masks of this module left of `secrets` masked,
/// in any case: a secret written whole, as it is or the way `{:?}` prints
/// it, and the beginning of one, three characters or more, right before the
/// `…` of a text cut short.
///
/// For a text nothing masks afterwards. Matches that overlap are shown as one
/// [`MASK`], and matches that touch as one each. A secret shorter than four
/// characters is left to the other masks.
pub fn mask_what_is_left<S: AsRef<str>>(text: &str, secrets: &[S]) -> String {
    let folded = Folded::of(text);
    let mut found: Vec<(usize, usize)> = secrets
        .iter()
        .map(AsRef::as_ref)
        .filter(|secret| secret.chars().count() >= DISTINCT)
        .flat_map(|secret| folded.holds(secret))
        .collect();
    found.sort_unstable();

    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (start, stop) in joined(found) {
        out.push_str(&text[copied..start]);
        out.push_str(MASK);
        copied = stop;
    }
    out.push_str(&text[copied..]);
    out
}

/// `sorted` with the ranges that overlap made one.
fn joined(sorted: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (start, stop) in sorted {
        match ranges.last_mut() {
            Some(last) if start < last.1 => last.1 = last.1.max(stop),
            _ => ranges.push((start, stop)),
        }
    }
    ranges
}

/// A text with its case folded, and where each of its characters went.
struct Folded {
    text: String,
    /// where a character starts here, and where it starts in the source
    starts: Vec<(usize, usize)>,
}

impl Folded {
    fn of(source: &str) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut starts = Vec::new();
        for (at, c) in source.char_indices() {
            starts.push((text.len(), at));
            text.extend(std::iter::once(c).default_case_fold());
        }
        starts.push((text.len(), source.len()));
        Self { text, starts }
    }

    /// Where the source holds `secret` whole, or a beginning of it at a cut.
    fn holds(&self, secret: &str) -> Vec<(usize, usize)> {
        let quoted = format!("{secret:?}");
        let written = fold_secret_case(&quoted[1..quoted.len() - 1]);
        let secret = Folded::of(secret);

        let mut found = self.whole(&secret.text);
        found.extend(self.whole(&written));
        for (cut, _) in self.text.match_indices(CUT) {
            // a beginning ends between two characters of the secret as it is,
            // not inside what one of them folds to
            let begun = (secret.starts.iter().skip(SHORTEST_PIECE).rev())
                .map(|&(len, _)| len)
                .find(|&len| self.text[..cut].ends_with(&secret.text[..len]));
            found.extend(begun.map(|len| self.source(cut - len, cut)));
        }
        found
    }

    /// Every match, the ones that overlap too.
    fn whole(&self, secret: &str) -> Vec<(usize, usize)> {
        (self.text.char_indices())
            .filter(|&(at, _)| self.text[at..].starts_with(secret))
            .map(|(at, _)| self.source(at, at + secret.len()))
            .collect()
    }

    /// The source characters a range here came from: a character only part
    /// of which is in the range is in whole.
    fn source(&self, start: usize, stop: usize) -> (usize, usize) {
        let first = self.starts.partition_point(|&(here, _)| here <= start) - 1;
        let after = self.starts.partition_point(|&(here, _)| here < stop);
        (self.starts[first].1, self.starts[after].1)
    }
}

#[cfg(test)]
#[path = "left_tests.rs"]
mod tests;
