//! What `runner up` says of how the runner serving a device was signed,
//! and when it refuses instead: a runner that is already there is not
//! built again, so a team or a prefix that differs from the ones it was
//! built with cannot be applied, and one the caller gave is not dropped.

use super::signed_as::BundlePrefix;
use crate::cmd::host_read_back as read_back;
use smix_capsule::runner::DEFAULT_BUNDLE_PREFIX;
use smix_capsule::runner::build_record::Signed;
use smix_lease::store::LeaseDir;

/// What the result carries, and a line for whoever reads the output.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Serving {
    /// The result's `runnerBundlePrefix`; `None` is a prefix nothing says.
    pub(crate) prefix: Option<String>,
    pub(crate) note: Option<String>,
}

/// How the runner this machine records as running for `udid` was signed.
/// The outer `None` is no such runner: the next one is built as asked.
/// The inner one is a runner whose build left no record.
pub(crate) fn of_the_runner_there(
    leases: &LeaseDir,
    udid: &str,
) -> Result<Option<Option<Signed>>, String> {
    let Some((_, proc)) = read_back::runner::recorded_runner(leases, udid)? else {
        return Ok(None);
    };
    let there = smix_lease::holder::probe_checked(&proc)
        .map_err(|e| format!("whether the runner recorded for {udid} still runs: {e}"))?;
    if !there.identity_matches {
        return Ok(None);
    }
    smix_capsule::runner::signed_as(leases, udid).map(Some)
}

fn stays(device: &str) -> String {
    format!(
        "It was not stopped and not built again. `smix runner down --device {device}` first, \
         then this command, builds it as asked."
    )
}

/// A team or a prefix the caller gave that `runner up` cannot apply to the
/// runner already there.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotInEffect {
    /// This machine holds no record of how the runner there was built, so
    /// what was `given` has nothing to be compared with.
    NoRecord { device: String, given: Vec<String> },
    /// The runner there was built by `team` under `built`, and `differs`
    /// says each value given that is not those.
    Differs {
        device: String,
        team: String,
        built: String,
        differs: Vec<String>,
    },
}

impl std::fmt::Display for NotInEffect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotInEffect::NoRecord { device, given } => write!(
                f,
                "the runner on {device} was started by a build that left no record of how \
                 it was signed (an smix before 27.0 writes none), so {} cannot be compared \
                 with the team and the bundle id prefix it has. {}",
                given.join(" and "),
                stays(device)
            ),
            NotInEffect::Differs {
                device,
                team,
                built,
                differs,
            } => write!(
                f,
                "the runner on {device} is already there, signed by team {team} as \
                 {built}.SmixRunner and {built}.SmixRunnerUITests: {}. {}",
                differs.join(", and "),
                stays(device)
            ),
        }
    }
}

/// How the runner there for `device` is signed, for the result of `runner
/// up`: `recorded` is what this machine wrote down when it was built,
/// `team` the one this command was given, `asked` the prefix it was given
/// or the device is registered with.
///
/// # Errors
///
/// A team or a prefix that was given and is not the one the runner was
/// built with, or that no record is there to compare with.
pub(crate) fn serving(
    device: &str,
    physical: bool,
    recorded: Option<&Signed>,
    team: Option<&str>,
    asked: Option<&BundlePrefix>,
) -> Result<Serving, NotInEffect> {
    if !physical {
        // built unsigned, under the project's ids
        return Ok(Serving {
            prefix: Some(DEFAULT_BUNDLE_PREFIX.to_string()),
            note: None,
        });
    }
    let Some(signed) = recorded else {
        let mut given = Vec::new();
        if let Some(team) = team {
            given.push(format!("--team {team}"));
        }
        if let Some(prefix) = asked {
            given.push(prefix.named());
        }
        if !given.is_empty() {
            return Err(NotInEffect::NoRecord {
                device: device.to_string(),
                given,
            });
        }
        return Ok(Serving {
            prefix: None,
            note: Some(format!(
                "this machine has no record of how the runner on {device} was signed, so \
                 the result does not say which bundle id prefix it has"
            )),
        });
    };
    let built = signed
        .bundle_prefix
        .as_deref()
        .unwrap_or(DEFAULT_BUNDLE_PREFIX);
    let mut differs = Vec::new();
    if let Some(team) = team.filter(|team| *team != signed.team) {
        differs.push(format!(
            "--team {team} was given and team {} is in effect",
            signed.team
        ));
    }
    if let Some(prefix) = asked.filter(|prefix| prefix.value != built) {
        differs.push(format!(
            "{} was given and {built} is in effect",
            prefix.named()
        ));
    }
    if !differs.is_empty() {
        return Err(NotInEffect::Differs {
            device: device.to_string(),
            team: signed.team.clone(),
            built: built.to_string(),
            differs,
        });
    }
    // nothing was given, so nothing given is dropped: the record is said
    let note = (asked.is_none() && built != DEFAULT_BUNDLE_PREFIX).then(|| {
        format!(
            "the runner on {device} was already there, signed by team {} as \
             {built}.SmixRunner and {built}.SmixRunnerUITests, and it was not built again: \
             this command named no prefix, and the project's own ids \
             ({DEFAULT_BUNDLE_PREFIX}) were not applied. `smix runner down --device \
             {device}` first, then this command, builds it under them",
            signed.team
        )
    });
    Ok(Serving {
        prefix: Some(built.to_string()),
        note,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILT_BY: &str = "ZZTEAM0001";

    fn signed(prefix: Option<&str>) -> Signed {
        Signed {
            team: BUILT_BY.into(),
            bundle_prefix: prefix.map(str::to_string),
        }
    }

    fn flag(value: &str) -> BundlePrefix {
        BundlePrefix {
            value: value.into(),
            registered_for: None,
        }
    }

    fn registered(value: &str) -> BundlePrefix {
        BundlePrefix {
            value: value.into(),
            registered_for: Some("phone".into()),
        }
    }

    fn all_in(said: impl std::fmt::Display, parts: &[&str]) {
        let said = said.to_string();
        for part in parts {
            assert!(said.contains(part), "{part:?} missing from: {said}");
        }
    }

    const DOWN_FIRST: &str = "It was not stopped and not built again. `smix runner down \
                              --device phone` first";

    // one test per row of the table in the cli reference, in its order

    #[test]
    fn row_1_a_prefix_flag_that_differs_from_the_record_is_refused() {
        let was = signed(Some("com.example.a"));
        let refusal = serving(
            "phone",
            true,
            Some(&was),
            None,
            Some(&flag("com.example.b")),
        )
        .expect_err("a prefix the caller typed was dropped");
        all_in(
            &refusal,
            &[
                "the runner on phone is already there",
                BUILT_BY,
                "com.example.a.SmixRunnerUITests",
                "--runner-bundle-prefix com.example.b was given and com.example.a is in effect",
                DOWN_FIRST,
            ],
        );
    }

    #[test]
    fn row_2_a_team_that_differs_from_the_record_is_refused() {
        let refusal = serving("phone", true, Some(&signed(None)), Some("ZZTEAM0009"), None)
            .expect_err("a team the caller typed was dropped");
        all_in(
            &refusal,
            &[
                "--team ZZTEAM0009 was given and team ZZTEAM0001 is in effect",
                DOWN_FIRST,
            ],
        );
        // both at once are both named
        let was = signed(Some("com.example.a"));
        let asked = flag("com.example.b");
        let refusal = serving("phone", true, Some(&was), Some("ZZTEAM0009"), Some(&asked))
            .expect_err("two values the caller typed were dropped");
        all_in(
            &refusal,
            &[
                "--team ZZTEAM0009 was given",
                "--runner-bundle-prefix com.example.b was given",
            ],
        );
    }

    #[test]
    fn row_3_a_registered_prefix_that_differs_from_the_record_is_refused() {
        let was = signed(Some("com.example.a"));
        let asked = registered("com.example.b");
        let refusal = serving("phone", true, Some(&was), None, Some(&asked))
            .expect_err("the prefix the device is registered with was dropped");
        all_in(
            &refusal,
            &[
                "com.example.b (registered for phone) was given and com.example.a is in effect",
                DOWN_FIRST,
            ],
        );
        // against a runner under the project's ids too
        let refusal = serving("phone", true, Some(&signed(None)), None, Some(&asked))
            .expect_err("the prefix the device is registered with was dropped");
        all_in(
            &refusal,
            &[&format!("{DEFAULT_BUNDLE_PREFIX} is in effect")],
        );
    }

    #[test]
    fn row_4_nothing_given_and_a_recorded_prefix_is_reported_with_a_line() {
        let was = signed(Some("com.example.a"));
        let said = serving("phone", true, Some(&was), None, None).expect("nothing was given");
        assert_eq!(said.prefix.as_deref(), Some("com.example.a"));
        all_in(
            &said.note.expect("no line says the runner was kept"),
            &[
                "the runner on phone was already there",
                BUILT_BY,
                "com.example.a.SmixRunner",
                "this command named no prefix",
                "smix runner down --device phone",
            ],
        );
    }

    #[test]
    fn row_5_what_was_given_is_what_is_recorded_and_no_line_is_said() {
        let was = signed(Some("com.example.a"));
        let as_built = Serving {
            prefix: Some("com.example.a".into()),
            note: None,
        };
        let same = flag("com.example.a");
        assert_eq!(
            serving("phone", true, Some(&was), Some(BUILT_BY), Some(&same)),
            Ok(as_built)
        );
        // no --team is a team the command did not name
        let kept = registered("com.example.a");
        assert_eq!(
            serving("phone", true, Some(&was), None, Some(&kept)).map(|said| said.note),
            Ok(None)
        );
        let plain = Serving {
            prefix: Some(DEFAULT_BUNDLE_PREFIX.into()),
            note: None,
        };
        assert_eq!(
            serving("phone", true, Some(&signed(None)), None, None),
            Ok(Serving {
                prefix: Some(DEFAULT_BUNDLE_PREFIX.into()),
                note: None,
            })
        );
        let own = flag(DEFAULT_BUNDLE_PREFIX);
        assert_eq!(
            serving("phone", true, Some(&signed(None)), None, Some(&own)),
            Ok(Serving {
                prefix: Some(DEFAULT_BUNDLE_PREFIX.into()),
                note: None,
            })
        );
        assert_eq!(serving("sim", false, None, None, None), Ok(plain));
    }

    #[test]
    fn row_6_a_value_given_for_a_runner_with_no_record_is_refused() {
        let no_record = "started by a build that left no record of how it was signed (an smix \
                         before 27.0 writes none)";
        let mut refused = 0;
        for (team, asked, named) in [
            (
                Some("ZZTEAM0009"),
                None,
                "--team ZZTEAM0009 cannot be compared",
            ),
            (
                None,
                Some(flag("com.example.b")),
                "--runner-bundle-prefix com.example.b cannot be compared",
            ),
            (
                None,
                Some(registered("com.example.b")),
                "com.example.b (registered for phone) cannot be compared",
            ),
        ] {
            let refusal = serving("phone", true, None, team, asked.as_ref())
                .expect_err("a value nothing could be compared with was dropped");
            all_in(
                &refusal,
                &["the runner on phone", no_record, named, DOWN_FIRST],
            );
            refused += 1;
        }
        assert_eq!(refused, 3);
    }

    #[test]
    fn row_7_nothing_given_for_a_runner_with_no_record_has_a_prefix_nothing_says() {
        let said = serving("phone", true, None, None, None).expect("nothing was given");
        assert_eq!(said.prefix, None, "a prefix nothing recorded was named");
        all_in(
            &said.note.expect("a line says why"),
            &["phone", "no record of how the runner"],
        );
    }
}
