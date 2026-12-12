//! How long `smix tap` looks for its target, and what a tap whose target
//! was not there when the looking ended says about the looking.

use super::ActError;
use smix_driver::TapLook;
use smix_error::FailureCode;
use smix_selector::Selector;
use std::time::Duration;

/// How long a tap on `selector` looks for it: `given` in milliseconds, or
/// the table's default for the selector when the caller said nothing.
pub(crate) fn bound(
    selector_str: &str,
    selector: &Selector,
    given: Option<u64>,
) -> Result<Duration, ActError> {
    match (TapLook::of(selector), given) {
        (Some(_), Some(ms)) => Ok(Duration::from_millis(ms)),
        (Some(look), None) => Ok(look.default_bound()),
        // a point is not looked for at all
        (None, None) => Ok(Duration::ZERO),
        (None, Some(_)) => Err(ActError::BadSelector(
            selector_str.to_string(),
            "a point is touched where it is, so there is nothing to look for; \
             --timeout-ms takes a selector that names an element"
                .into(),
        )),
    }
}

/// The fields a tap whose target was not there says about the looking:
/// how long it looked, and whether that was one look.
pub(crate) fn looked(
    bound: Duration,
    spent: Duration,
) -> serde_json::Map<String, serde_json::Value> {
    let spent = u64::try_from(spent.as_millis()).unwrap_or(u64::MAX);
    crate::outcome::fields!({ "lookedMs": spent, "lookedOnce": bound.is_zero() })
}

/// How long it looked, as the end of its sentence.
fn for_how_long(bound: Duration) -> String {
    if bound.is_zero() {
        "looked once".into()
    } else {
        format!("looked for {} ms", bound.as_millis())
    }
}

/// `e` from a tap that looked for `bound` and took `spent`: when it ended
/// because the target was not there, or still not reachable, at the end of
/// the looking, its sentence names the bound and its fields say how long
/// it looked. Any other failure is as it was.
pub(crate) fn not_there(e: ActError, bound: Duration, spent: Duration) -> ActError {
    match e {
        ActError::Failed {
            said,
            mut failure,
            after,
            mut own,
        } if matches!(
            failure.code,
            FailureCode::ElementNotFound | FailureCode::NotVisible
        ) =>
        {
            let how_long = for_how_long(bound);
            failure.message = format!("{} ({how_long})", failure.message);
            own.extend(looked(bound, spent));
            ActError::Failed {
                said: format!("{said} ({how_long})"),
                failure,
                after,
                own,
            }
        }
        other => other,
    }
}

/// `smix tap ocrText:<needle>`: the text looked for by recognition for
/// `bound`, then touched at the middle of its frame.
pub(crate) async fn tap_ocr(
    d: &dyn smix_driver::Driver,
    needle: &str,
    locales: &[String],
    bound: Duration,
) -> Result<(), ActError> {
    let began = std::time::Instant::now();
    let ms = u64::try_from(bound.as_millis()).unwrap_or(u64::MAX);
    let look = || super::ocr_frame(d, needle, locales);
    let Some(f) = super::target_wait::target(ms, look, Option::is_some).await? else {
        return Err(ActError::Timeout {
            selector: format!("ocrText:{needle}"),
            timeout_ms: ms,
            read: looked(bound, began.elapsed()),
        });
    };
    d.tap_at_norm_coord(f.mid_x(), f.mid_y())
        .await
        .map_err(ActError::prompt)?;
    println!(
        "tapped: ocrText={needle} at ({:.3}, {:.3}) — not verified: an OCR hit is a text frame, not a resolved element",
        f.mid_x(),
        f.mid_y()
    );
    let unresolved = "an OCR hit is a text frame, not a resolved element";
    super::changes::TAP
        .done(super::acted_on(), super::Verified::No(unresolved.into()))
        .noted()
        .print();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sentence_names_the_bound_or_one_look() {
        assert_eq!(for_how_long(Duration::ZERO), "looked once");
        assert_eq!(
            for_how_long(Duration::from_millis(1500)),
            "looked for 1500 ms"
        );
    }

    /// `smix tap --help` says the default in words; it is read from the
    /// table so the two cannot drift.
    #[test]
    fn the_help_states_the_table_s_defaults() {
        let mut cmd = <crate::Cli as clap::CommandFactory>::command();
        let tap = cmd.find_subcommand_mut("tap").expect("a tap command");
        let help = tap.render_long_help().to_string();
        let mut rows = 0;
        for look in TapLook::ALL {
            let said = match look {
                TapLook::Tree => format!("{} s", look.default_bound().as_secs()),
                TapLook::Ocr => {
                    assert!(look.default_bound().is_zero());
                    "looked for once".to_string()
                }
            };
            assert!(
                help.contains(&said),
                "`tap --help` does not say {said:?}: {help}"
            );
            rows += 1;
        }
        assert_eq!(rows, 2);
    }
}
