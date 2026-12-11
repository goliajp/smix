//! The code of a source file that ships, as the source scans read it.
//!
//! Cutting a file at its first test attribute hid the code after a test
//! item declared in the middle of a file (`outcome.rs` declares a test
//! module before the function that builds a finished result). Each test
//! item is blanked instead, and the code after it is still read.

/// `text` with every item under a test attribute blanked, line breaks kept.
///
/// The item runs to its `;` or to the `}` closing its first `{`, whichever
/// comes first.
pub(super) fn shipped(text: &str) -> String {
    // split so that a scan of this file does not read the literal as an
    // attribute
    let marker = concat!("#[cfg", "(test)]");
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = text[at..].find(marker) {
        let start = at + found;
        let after = start + marker.len();
        let brace = text[after..].find('{').map(|i| after + i);
        let semi = text[after..].find(';').map(|i| after + i);
        let end = match (brace, semi) {
            (Some(b), Some(s)) if s < b => s + 1,
            (None, Some(s)) => s + 1,
            (Some(b), _) => closing(text, b),
            (None, None) => text.len(),
        };
        out.push_str(&text[at..start]);
        out.extend(
            text[start..end]
                .chars()
                .map(|c| if c == '\n' { '\n' } else { ' ' }),
        );
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// The index just past the `}` closing the `{` at `open`; braces inside a
/// string literal do not count.
fn closing(text: &str, open: usize) -> usize {
    let bytes = text.as_bytes();
    let (mut depth, mut i, mut quoted) = (0usize, open, false);
    while i < bytes.len() {
        match (quoted, bytes[i]) {
            (true, b'\\') => i += 1,
            (true, b'"') | (false, b'"') => quoted = !quoted,
            (false, b'{') => depth += 1,
            (false, b'}') => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    text.len()
}

#[test]
fn code_after_a_test_item_in_the_middle_of_a_file_is_still_read() {
    let attribute = concat!("#[cfg", "(test)]");
    let text = format!(
        "fn a() {{ before }}\n{attribute}\nmod tests;\nfn b() {{ after }}\n\
         {attribute}\nmod inline {{ fn c() {{ \"}}\"; hidden }} }}\nfn d() {{ last }}\n"
    );
    let read = shipped(&text);
    for kept in ["before", "after", "last"] {
        assert!(read.contains(kept), "{kept} is shipped code: {read}");
    }
    assert!(!read.contains("hidden"), "a test module is not: {read}");
    assert!(
        !read.contains("mod tests"),
        "nor a test module's declaration"
    );
    assert_eq!(read.lines().count(), text.lines().count());
}
