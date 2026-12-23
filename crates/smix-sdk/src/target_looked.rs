//! What a target that was looked for until a bound, and was not there when
//! the looking ended, says about the looking. One place for the words, so
//! every surface that looks for a target says it the same way.

use smix_selector_resolver::failure::ExpectationFailure;
use std::time::Duration;

/// How long it looked, as the end of a sentence.
pub fn for_how_long(bound: Duration) -> String {
    if bound.is_zero() {
        "looked once".into()
    } else {
        format!("looked for up to {} ms", bound.as_millis())
    }
}

/// The fields a target that was not there says about the looking: how long
/// it looked, and whether that was one look.
pub fn fields(bound: Duration, spent: Duration) -> serde_json::Map<String, serde_json::Value> {
    let spent = u64::try_from(spent.as_millis()).unwrap_or(u64::MAX);
    let mut read = serde_json::Map::new();
    read.insert("lookedMs".into(), spent.into());
    read.insert("lookedOnce".into(), bound.is_zero().into());
    read
}

/// `e` from a look that took `spent` of `bound`: when its code
/// `ends_a_look()`, the sentence ends with how long it looked and the two
/// fields are returned; any other failure is returned as it was, with no
/// fields.
pub fn not_there(
    mut e: ExpectationFailure,
    bound: Duration,
    spent: Duration,
) -> (
    ExpectationFailure,
    Option<serde_json::Map<String, serde_json::Value>>,
) {
    if !e.code.ends_a_look() {
        return (e, None);
    }
    e.message = format!("{} ({})", e.message, for_how_long(bound));
    (e, Some(fields(bound, spent)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_error::FailureCode;
    use smix_selector_resolver::failure::FailureInit;

    fn failed(code: FailureCode) -> ExpectationFailure {
        ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "id=btn_go was not there".into(),
            ..FailureInit::caused_by(code.usual_cause())
        })
    }

    #[test]
    fn the_sentence_names_the_bound_or_one_look() {
        assert_eq!(for_how_long(Duration::ZERO), "looked once");
        assert_eq!(
            for_how_long(Duration::from_millis(1500)),
            "looked for up to 1500 ms"
        );
    }

    #[test]
    fn the_fields_say_how_long_and_whether_once() {
        let once = fields(Duration::ZERO, Duration::from_millis(7));
        assert_eq!(once.len(), 2, "{once:?}");
        assert_eq!(once["lookedMs"], 7);
        assert_eq!(once["lookedOnce"], true);
        let long = fields(Duration::from_millis(1500), Duration::from_millis(1504));
        assert_eq!(long["lookedMs"], 1504);
        assert_eq!(long["lookedOnce"], false);
    }

    /// A target that was not there, or still not reachable, ends its
    /// sentence with the looking; a touch that went in and landed elsewhere
    /// did not end a look and says nothing about looking.
    #[test]
    fn only_a_look_that_ended_says_how_long_it_looked() {
        let mut rows = 0;
        for (code, marked) in [
            (FailureCode::ElementNotFound, true),
            (FailureCode::NotVisible, true),
            (FailureCode::TapMissed, false),
        ] {
            let (e, read) = not_there(
                failed(code),
                Duration::from_millis(1500),
                Duration::from_millis(9),
            );
            if marked {
                assert_eq!(
                    e.message,
                    "id=btn_go was not there (looked for up to 1500 ms)"
                );
                assert_eq!(read.expect("fields")["lookedMs"], 9);
            } else {
                assert_eq!(e.message, "id=btn_go was not there");
                assert!(read.is_none(), "{read:?}");
            }
            assert_eq!(e.code, code);
            rows += 1;
        }
        assert_eq!(rows, 3);
    }
}
