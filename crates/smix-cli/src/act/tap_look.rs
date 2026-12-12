//! How long `smix tap` looks for its target, and what a tap whose target
//! was not there when the looking ended says about the looking.

use super::ActError;
use smix_driver::TargetLook;
use smix_selector::Selector;
use std::time::Duration;

/// How long a tap on `selector` looks for it: `given` in milliseconds, or
/// the table's default for the selector when the caller said nothing.
pub(crate) fn bound(
    selector_str: &str,
    selector: &Selector,
    given: Option<u64>,
) -> Result<Duration, ActError> {
    match (TargetLook::of(selector), given) {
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
        format!("looked for up to {} ms", bound.as_millis())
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
        } if failure.code.ends_a_look() => {
            let told = format!("{} ({})", failure.message, for_how_long(bound));
            // the sentence is the first of several lines when the screen
            // is printed under it: the suffix goes on the sentence's line
            let said = said.replacen(&failure.message, &told, 1);
            failure.message = told;
            own.extend(looked(bound, spent));
            ActError::Failed {
                said,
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

    use smix_error::FailureCode;
    use smix_selector_resolver::failure::{ExpectationFailure, FailureInit};

    /// A driver's failure with `code`, said with its selector under it.
    fn failed(code: FailureCode) -> ActError {
        ActError::prompt(ExpectationFailure::new(FailureInit {
            code: Some(code),
            message: "id=btn_go was not there".into(),
            selector: Some(Selector::Id {
                id: "btn_go".into(),
                modifiers: smix_selector::Modifiers::default(),
            }),
            ..FailureInit::caused_by(code.usual_cause())
        }))
    }

    /// The text for a person has the screen under the sentence; the bound
    /// is said at the end of the sentence's own line, not after the screen.
    #[test]
    fn the_bound_ends_the_sentence_s_line() {
        let mut rows = 0;
        for code in [FailureCode::ElementNotFound, FailureCode::NotVisible] {
            let e = not_there(failed(code), Duration::ZERO, Duration::from_millis(7));
            let ActError::Failed {
                said, failure, own, ..
            } = e
            else {
                panic!("not a driver's failure")
            };
            assert!(said.lines().count() > 1, "{said}");
            let first = said.lines().next().expect("a line");
            assert!(first.ends_with("was not there (looked once)"), "{said}");
            assert_eq!(said.matches("(looked once)").count(), 1, "{said}");
            assert!(failure.message.ends_with("(looked once)"));
            assert_eq!(own["lookedMs"], 7);
            rows += 1;
        }
        assert_eq!(rows, 2);
    }

    /// A touch that went in and landed elsewhere did not end a look: it
    /// says nothing about looking.
    #[test]
    fn a_missed_touch_says_nothing_about_looking() {
        let e = not_there(
            failed(FailureCode::TapMissed),
            Duration::ZERO,
            Duration::ZERO,
        );
        let ActError::Failed {
            said, failure, own, ..
        } = e
        else {
            panic!("not a driver's failure")
        };
        assert!(!said.contains("(looked"), "{said}");
        assert_eq!(failure.message, "id=btn_go was not there");
        assert!(own.is_empty(), "{own:?}");
    }

    #[test]
    fn the_sentence_names_the_bound_or_one_look() {
        assert_eq!(for_how_long(Duration::ZERO), "looked once");
        assert_eq!(
            for_how_long(Duration::from_millis(1500)),
            "looked for up to 1500 ms"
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
        for look in TargetLook::ALL {
            let said = match look {
                TargetLook::Tree => format!("{} s", look.default_bound().as_secs()),
                TargetLook::Ocr => {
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

    /// Whether `help` states `n` on its own: not as part of a longer number
    /// or a range such as `3-5s`.
    fn states(help: &str, n: &str) -> bool {
        help.match_indices(n).any(|(at, _)| {
            let before = help[..at].chars().next_back();
            let after = help[at + n.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-')
                && !after.is_some_and(|c| c.is_ascii_alphanumeric())
        })
    }

    /// Every command whose help states the usual bound, and the words it
    /// states it in, read from `TargetLook::USUAL_MS`.
    fn the_bound_said() -> [(&'static str, String); 2] {
        let ms = TargetLook::USUAL_MS;
        [
            ("smix tap", format!("{} s", ms / 1000)),
            ("smix wait-for", format!("[default: {ms}]")),
        ]
    }

    fn bound_helps(cmd: &mut clap::Command, path: &str, out: &mut Vec<(String, String)>) {
        out.push((path.to_string(), cmd.render_long_help().to_string()));
        for sub in cmd.get_subcommands_mut() {
            let name = format!("{path} {}", sub.get_name());
            bound_helps(sub, &name, out);
        }
    }

    /// A help that states the usual bound says the number `USUAL_MS` holds,
    /// and the commands that state it are exactly the listed ones: a new
    /// sentence with the number is checked here or it is red.
    #[test]
    fn every_help_that_states_the_bound_reads_it_from_the_table() {
        let mut helps = Vec::new();
        let mut cli = <crate::Cli as clap::CommandFactory>::command();
        bound_helps(&mut cli, "smix", &mut helps);
        let ms = TargetLook::USUAL_MS;
        let secs = ms / 1000;
        // every spelling a help could use for the bound, in seconds or ms;
        // the bare number is how clap renders a `[default: ..]`
        let spellings = [
            format!("{secs}s"),
            format!("{secs} s"),
            format!("{secs} seconds"),
            format!("{ms}ms"),
            format!("{ms} ms"),
            ms.to_string(),
        ];
        let mut stating: Vec<&str> = helps
            .iter()
            .filter(|(_, h)| spellings.iter().any(|w| states(h, w)))
            .map(|(p, _)| p.as_str())
            .collect();
        stating.sort_unstable();
        let said = the_bound_said();
        let mut listed: Vec<&str> = said.iter().map(|(p, _)| *p).collect();
        listed.sort_unstable();
        assert_eq!(stating, listed, "the helps that state {ms} ms");
        for (path, words) in &said {
            let (_, help) = helps
                .iter()
                .find(|(p, _)| p == path)
                .expect("a listed command");
            assert!(
                help.contains(words.as_str()),
                "`{path} --help` does not say {words:?}: {help}"
            );
        }
        assert!(helps.len() > 50, "{} helps read", helps.len());
    }
}
