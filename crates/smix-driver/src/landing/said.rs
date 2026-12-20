//! How a failure and a warning name the elements a touch met.

use crate::{ActOutcome, ActVerdict, HitElement};

/// `e` by the strongest name it has. A name is quoted: what masks a secret
/// finds a piece of it only between quotes.
pub(crate) fn describe_hit(e: &HitElement) -> String {
    if !e.identifier.is_empty() {
        format!("id=\"{}\"", e.identifier)
    } else if !e.label.is_empty() {
        format!("label={:?}", e.label)
    } else {
        format!(
            "an unnamed element at ({:.0},{:.0} {:.0}x{:.0})",
            e.frame.0, e.frame.1, e.frame.2, e.frame.3
        )
    }
}

/// What follows an identifier in a runner's sentences about a touch.
const AFTER_AN_IDENTIFIER: [&str; 5] = [
    " < ",
    "; it ",
    " is at (",
    " first, a View",
    " under it takes it",
];

/// `said`, a runner's sentence about a touch, with the identifiers it writes
/// bare (`id=toast`) quoted as [`describe_hit`] quotes them.
pub(crate) fn identifiers_quoted(said: &str) -> String {
    let mut out = String::with_capacity(said.len());
    let mut rest = said;
    while let Some(at) = rest.find("id=") {
        let (before, named) = rest.split_at(at + "id=".len());
        out.push_str(before);
        rest = named;
        let a_word = before
            .strip_suffix("id=")
            .is_some_and(|b| b.is_empty() || b.ends_with(' '));
        if !a_word || named.starts_with('"') {
            continue;
        }
        let end = AFTER_AN_IDENTIFIER
            .iter()
            .filter_map(|after| named.find(after))
            .min()
            .unwrap_or(named.len());
        out.push_str(&format!("\"{}\"", &named[..end]));
        rest = &named[end..];
    }
    out.push_str(rest);
    out
}

/// Print the warning of a touch that missed and was let through, in the
/// words `unsaid` makes of it.
pub(crate) fn warn_of_a_miss(outcome: &ActOutcome, unsaid: impl Fn(&str) -> String) {
    if let ActVerdict::Missed(why) = &outcome.verdict {
        eprintln!(
            "smix: warning: tap did not land where it aimed: {}",
            unsaid(why)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runner_s_bare_identifiers_are_quoted_and_the_rest_stays() {
        for (said, quoted) in [
            ("id=toast", r#"id="toast""#),
            ("nothing named", "nothing named"),
            (
                r#"id=a b < "Row" < id=c; it is drawn over id=d"#,
                r#"id="a b" < "Row" < id="c"; it is drawn over id="d""#,
            ),
            (
                "id=go is at (4,9 1×1), not (4,9 1×2)",
                r#"id="go" is at (4,9 1×1), not (4,9 1×2)"#,
            ),
            (
                "the touch reaches id=a first, a View; if not, id=b under it takes it",
                r#"the touch reaches id="a" first, a View; if not, id="b" under it takes it"#,
            ),
            (r#"id="done" pid=4"#, r#"id="done" pid=4"#),
        ] {
            assert_eq!(identifiers_quoted(said), quoted);
        }
    }
}
