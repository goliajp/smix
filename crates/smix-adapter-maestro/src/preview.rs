//! The start of a flow's own text, for a message that quotes it.

/// The first `max` bytes of `text`, cut back to where a character ends:
/// a script with a multi-byte character across byte `max` is quoted up
/// to the character before it.
pub(crate) fn head(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::head;

    #[test]
    fn a_short_text_is_whole_and_a_long_one_is_cut_at_the_limit() {
        assert_eq!(head("document.title", 40), "document.title");
        assert_eq!(head("abcdef", 3), "abc");
        assert_eq!(head("", 0), "");
    }

    /// Cutting at the byte used to end the run in a panic for a script
    /// with a multi-byte character across it.
    #[test]
    fn a_character_across_the_limit_is_left_out_whole() {
        // each of these is three bytes
        let script = "タイトルを読む";
        for max in 0..=script.len() {
            let cut = head(script, max);
            assert!(script.starts_with(cut), "{max}");
            assert_eq!(cut.len(), max - max % 3, "{max}");
        }
        assert_eq!(head("aé", 2), "a");
    }
}
