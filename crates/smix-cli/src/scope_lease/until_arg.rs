//! `--until`, checked before a scope file is touched.

/// `Some(2)` when `until` is a span too large to count from now, said on
/// stderr; the scope is then left as it was.
pub(super) fn refused(until: Option<&str>, now: chrono::DateTime<chrono::Utc>) -> Option<u8> {
    let why = until.and_then(|u| smix_lease::scope::until_label(u, now).err())?;
    eprintln!("lease: {why}");
    Some(2)
}

#[cfg(test)]
mod tests {
    use super::refused;

    #[test]
    fn a_span_too_large_is_refused_before_anything_is_written() {
        let now = chrono::Utc::now();
        assert_eq!(refused(Some("+99999999999999h"), now), Some(2));
        assert_eq!(refused(Some("+45m build"), now), None);
        assert_eq!(refused(Some("23:30 nightly"), now), None);
        assert_eq!(refused(None, now), None);
    }
}
