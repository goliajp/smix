//! A failure with a secret taken out of everything it says.

use caseless::Caseless;

mod left;
pub use left::mask_what_is_left;

/// What a secret is shown as.
pub const MASK: &str = "***";

/// Pieces of a secret shorter than this are left alone where they stand
/// by themselves: two characters of a password say nothing, and masking
/// every "ab" in a message would make it unreadable.
const SHORTEST_PIECE: usize = 3;

/// Shorter than this, a value is masked only where it stands as a word of its
/// own, and not inside other words:
/// a fill of `d` turned every d on the screen into `***`, and a value that
/// short is not one a reader of the output could take anything from.
const DISTINCT: usize = 4;

/// `text` with every whole `secret`, and every quoted piece of it, masked.
pub fn mask(text: &str, secret: &str) -> String {
    mask_but(text, secret, |_| false)
}

/// [`mask`] for a text that was typed and not declared a secret: a piece of
/// it stays where it is an element's identifier, written `id="…"`, which the
/// reader needs to find the element.
pub fn mask_typed(text: &str, typed: &str) -> String {
    mask_but(text, typed, |before| before.ends_with("id="))
}

/// [`mask`], leaving a quoted piece that `kept` says may be read, from what
/// stands before its quote.
fn mask_but(text: &str, secret: &str, kept: impl Fn(&str) -> bool) -> String {
    if secret.is_empty() {
        return text.to_owned();
    }
    let whole = if secret.chars().count() < DISTINCT {
        as_word(text, secret)
    } else {
        text.replace(secret, MASK)
    };
    mask_quotes(&whole, |before, quoted| {
        is_piece(quoted, secret) && !kept(before)
    })
}

/// Mask a declared secret and its quoted pieces without regard to case.
pub fn mask_declared_secret(text: &str, secret: &str) -> String {
    mask_declared(text, secret, false)
}

/// Mask a declared secret in an element's text, including when the entire
/// element is a piece of it in another case.
pub fn mask_declared_field(text: &str, secret: &str) -> String {
    mask_declared(text, secret, true)
}

fn mask_declared(text: &str, secret: &str, entire_field: bool) -> String {
    if secret.is_empty() {
        return text.to_owned();
    }
    let chars = secret.chars().count();
    let folded = fold_secret_case(secret);
    if entire_field && is_folded_piece(text, &folded, chars) {
        return MASK.to_string();
    }
    let whole = mask_folded(text, &folded, chars < DISTINCT);
    mask_quotes(&whole, |_, quoted| is_folded_piece(quoted, &folded, chars))
}

/// `is_secret` is given what stands before the quote and what is in it.
fn mask_quotes(text: &str, is_secret: impl Fn(&str, &str) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        let before = &rest[..open];
        out.push_str(&rest[..=open]);
        rest = &rest[open + 1..];
        let Some(close) = rest.find('"') else {
            break;
        };
        let quoted = &rest[..close];
        if is_secret(before, quoted) {
            out.push_str(MASK);
        } else {
            out.push_str(quoted);
        }
        out.push('"');
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Compare the case of secret text using Unicode's default case folding.
pub fn fold_secret_case(text: &str) -> String {
    text.chars().default_case_fold().collect()
}

fn is_folded_piece(text: &str, folded_secret: &str, secret_chars: usize) -> bool {
    text.chars().count() >= SHORTEST_PIECE.min(secret_chars)
        && folded_secret.contains(&fold_secret_case(text))
}

fn mask_folded(text: &str, folded_secret: &str, only_whole_words: bool) -> String {
    let mut folded = String::with_capacity(text.len());
    let mut boundaries = Vec::new();
    for (source, c) in text.char_indices() {
        boundaries.push((folded.len(), source));
        folded.extend(std::iter::once(c).default_case_fold());
    }
    boundaries.push((folded.len(), text.len()));

    // A folded character may expand. If a match crosses only part of
    // such an expansion, the whole original character is still masked.
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for (at, found) in folded.match_indices(folded_secret) {
        let start = boundaries[boundaries.partition_point(|&(p, _)| p <= at) - 1].1;
        let stop = boundaries[boundaries.partition_point(|&(p, _)| p < at + found.len())].1;
        if stop <= copied {
            continue;
        }
        if only_whole_words
            && (text[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
                || text[stop..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric))
        {
            continue;
        }
        out.push_str(&text[copied..start.max(copied)]);
        out.push_str(MASK);
        copied = stop;
    }
    out.push_str(&text[copied..]);
    out
}

/// An element's own text: masked whole when it is the secret or a piece
/// of it, otherwise with the secret masked inside it.
pub fn mask_field(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        return text.to_owned();
    }
    if is_piece(text, secret) {
        MASK.to_string()
    } else if secret.chars().count() < DISTINCT {
        as_word(text, secret)
    } else {
        text.replace(secret, MASK)
    }
}

/// `text` with `secret` masked where no letter or digit touches it.
fn as_word(text: &str, secret: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(secret) {
        let (before, after) = (
            rest[..at].chars().next_back(),
            rest[at + secret.len()..].chars().next(),
        );
        out.push_str(&rest[..at]);
        out.push_str(if word(before) || word(after) {
            secret
        } else {
            MASK
        });
        rest = &rest[at + secret.len()..];
    }
    out.push_str(rest);
    out
}

fn is_piece(s: &str, secret: &str) -> bool {
    s.chars().count() >= SHORTEST_PIECE.min(secret.chars().count())
        && !s.is_empty()
        && secret.contains(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_secret_leaves_text_intact() {
        assert_eq!(mask("the field", ""), "the field");
        assert_eq!(mask_field("the field", ""), "the field");
    }

    #[test]
    fn a_value_too_short_to_tell_apart_is_masked_only_where_it_stands_whole() {
        // a consumer's `smix fill --text d`: "To***ay", "What was ***etecte***"
        let said = r#"typed "d" into f; the screen reads "Today" and "What was detected""#;
        assert_eq!(
            mask(said, "d"),
            r#"typed "***" into f; the screen reads "Today" and "What was detected""#
        );
        assert_eq!(mask_field("Today", "d"), "Today");
        assert_eq!(mask_field("d", "d"), MASK);
    }

    #[test]
    fn the_secret_and_quoted_pieces_of_it_are_masked() {
        let said = r#"input-text: typed "run1-first" into f in 1 chunk(s); the field held "" and holds "un1-first"."#;
        assert_eq!(
            mask(said, "run1-first"),
            r#"input-text: typed "***" into f in 1 chunk(s); the field held "" and holds "***"."#
        );
        // a quoted word that is not a piece of the secret stays
        assert_eq!(
            mask(r#"id "input-password""#, "hunter2"),
            r#"id "input-password""#
        );
        // a piece shorter than three characters stays where it stands alone
        assert_eq!(mask(r#"held "hu""#, "hunter2"), r#"held "hu""#);
        // a short secret is masked whole
        assert_eq!(mask("typed ab here", "ab"), "typed *** here");
    }

    #[test]
    fn a_typed_text_leaves_the_identifiers_that_are_pieces_of_it() {
        let said = r#"aimed at id="email", which holds "my-email", typed my-email@x.jp"#;
        assert_eq!(
            mask_typed(said, "my-email@x.jp"),
            r#"aimed at id="email", which holds "***", typed ***"#
        );
        assert_eq!(
            mask_declared_secret(said, "my-email@x.jp"),
            r#"aimed at id="***", which holds "***", typed ***"#
        );
    }

    #[test]
    fn declared_secrets_keep_original_boundaries_when_lowercase_expands() {
        assert_eq!(
            mask_declared_secret("İZé | 保留 | i\u{307}zÉ", "i\u{307}zé"),
            "*** | 保留 | ***"
        );
        assert_eq!(mask_declared_secret("İ and É", "é"), "İ and ***");
        assert_eq!(
            mask_declared_secret("ΟΣ / οσ / ος", "ος"),
            "*** / *** / ***"
        );
        assert_eq!(mask_declared_field("ΟΣ", "ος"), MASK);
        assert_eq!(
            mask_declared_secret("ẞ, ß, SS; bleibt groß", "ß"),
            "***, ***, ***; bleibt groß"
        );
        assert_eq!(mask_declared_secret("I / ı", "i"), "*** / ı");
        assert_eq!(
            mask_declared_secret("dd D d Do d", "d"),
            "dd *** *** Do ***"
        );
    }

    #[test]
    fn declared_secret_masks_repeated_mixed_case_and_quoted_pieces_only() {
        assert_eq!(
            mask_declared_secret(r#"HuntEr2 after "UnTER2" and "status" hUNTER2"#, "hunter2"),
            r#"*** after "***" and "status" ***"#
        );
        assert_eq!(mask_declared_field("UnTER2", "hunter2"), MASK);
        assert_eq!(
            mask_declared_field("label HuntEr2: still enabled", "hunter2"),
            "label ***: still enabled"
        );
        assert_eq!(mask_declared_field("Label", ""), "Label");
        assert_eq!(
            mask_declared_secret("HuntEr2 no leak", ""),
            "HuntEr2 no leak"
        );
    }
}
