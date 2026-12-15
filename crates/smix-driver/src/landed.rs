//! The criterion both runners apply to a typed field, held here so the
//! cases they share can be run against it.

/// Whether a field that read `before` and then `after` holds `want` put in
/// once, at one place and nothing else changed; a masked field is judged
/// by its length alone. The criterion both runners apply to a typed field.
#[doc(hidden)]
pub fn landed(before: &str, after: &str, want: &str, masked: bool) -> bool {
    let before: Vec<char> = before.chars().collect();
    let after_count = after.chars().count();
    if masked {
        return after_count.checked_sub(before.len()) == Some(want.chars().count());
    }
    (0..=before.len()).any(|at| {
        let put: String = before[..at]
            .iter()
            .copied()
            .chain(want.chars())
            .chain(before[at..].iter().copied())
            .collect();
        put == after
    })
}
