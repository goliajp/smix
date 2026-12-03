//! A holder's `until`: free text, where a leading `+45m` is a span that
//! starts when the scope is granted, not when it was asked for.

use chrono::{DateTime, Utc};

/// `+45m build` → `14:20 build` in local time, counted from `now`;
/// anything else as written. Also `+SECS`, `+90s` and `+Nh`.
///
/// # Errors
///
/// A span too large to count from `now`.
pub fn until_label(raw: &str, now: DateTime<Utc>) -> Result<String, String> {
    let Some(rest) = raw.strip_prefix('+') else {
        return Ok(raw.to_string());
    };
    let (amount, note) = rest.split_once(' ').unwrap_or((rest, ""));
    let (digits, unit) = if let Some(m) = amount.strip_suffix('m') {
        (m, 60)
    } else if let Some(h) = amount.strip_suffix('h') {
        (h, 3600)
    } else {
        (amount.strip_suffix('s').unwrap_or(amount), 1)
    };
    let Ok(n) = digits.parse::<i64>() else {
        return Ok(raw.to_string());
    };
    let at = n
        .checked_mul(unit)
        .and_then(chrono::Duration::try_seconds)
        .and_then(|span| now.checked_add_signed(span));
    let Some(at) = at else {
        return Err(format!(
            "--until {raw:?} is too far ahead to count from now; give a clock time or a shorter span"
        ));
    };
    let at = at.with_timezone(&chrono::Local).format("%H:%M");
    Ok(format!("{at} {note}").trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_until_becomes_a_clock_time_and_keeps_its_note() {
        let t = DateTime::parse_from_rfc3339("2026-11-23T13:35:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        let base = t.with_timezone(&chrono::Local).format("%H:%M").to_string();
        let label = |raw| until_label(raw, t).expect("a span that can be counted");
        assert_ne!(label("+45m build"), "+45m build");
        assert!(label("+45m build").ends_with(" build"));
        assert!(
            !label("+2h").contains(&base),
            "two hours on is another time"
        );
        assert_eq!(label("+90 x"), label("+90s x"));
        assert_eq!(label("23:30 nightly"), "23:30 nightly");
        assert_eq!(label("+soon"), "+soon");
    }

    #[test]
    fn a_span_too_large_to_count_is_an_error_not_a_crash() {
        let t = DateTime::parse_from_rfc3339("2026-11-23T13:35:00+00:00")
            .unwrap()
            .with_timezone(&Utc);
        for raw in [
            "+9223372036854775807m x",
            "+99999999999999h",
            "+9223372036854775807",
        ] {
            let got = until_label(raw, t);
            assert!(
                got.as_ref()
                    .is_err_and(|e| e.contains(raw) && e.contains("too far")),
                "expected Err naming {raw:?} as too far, got {got:?}"
            );
        }
        let base = (t + chrono::Duration::minutes(45))
            .with_timezone(&chrono::Local)
            .format("%H:%M");
        assert_eq!(until_label("+45m build", t), Ok(format!("{base} build")));
    }
}
