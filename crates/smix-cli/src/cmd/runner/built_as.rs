//! What `runner up` says of how the runner serving a device was signed.

use super::up::BundlePrefix;
use smix_capsule::runner::DEFAULT_BUNDLE_PREFIX;
use smix_capsule::runner::build_record::Signed;

/// What the result carries, and a line for whoever reads the output.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Serving {
    /// The result's `runnerBundlePrefix`; `None` is a prefix nothing says.
    pub(crate) prefix: Option<String>,
    pub(crate) note: Option<String>,
}

/// How the runner on `device` is signed once `runner up` has returned:
/// `recorded` is what this machine wrote down when it was built, `team`
/// and `asked` what this command was told.
pub(crate) fn serving(
    _device: &str,
    _physical: bool,
    _recorded: Option<&Signed>,
    _team: Option<&str>,
    asked: Option<&BundlePrefix>,
) -> Serving {
    Serving {
        prefix: Some(
            asked
                .map_or(DEFAULT_BUNDLE_PREFIX, |p| p.value.as_str())
                .to_string(),
        ),
        note: None,
    }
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

    fn all_in(note: &str, parts: &[&str]) {
        for part in parts {
            assert!(note.contains(part), "{part:?} missing from: {note}");
        }
    }

    #[test]
    fn what_is_said_is_how_the_serving_runner_was_built_not_what_was_asked() {
        let was = signed(Some("com.example.a"));
        let said = serving(
            "phone",
            true,
            Some(&was),
            None,
            Some(&flag("com.example.b")),
        );
        assert_eq!(
            said.prefix.as_deref(),
            Some("com.example.a"),
            "the result names the prefix this command was given; the runner serving was \
             signed under another"
        );
        let note = said.note.expect("no line says the prefix was not applied");
        all_in(
            &note,
            &[
                "the runner on phone",
                BUILT_BY,
                "com.example.a",
                "--runner-bundle-prefix com.example.b was not applied",
                "smix runner down --device phone",
            ],
        );

        let registered = BundlePrefix {
            value: "com.example.b".into(),
            registered_for: Some("phone".into()),
        };
        let said = serving("phone", true, Some(&was), None, Some(&registered));
        assert_eq!(said.prefix.as_deref(), Some("com.example.a"));
        all_in(
            &said.note.expect("a registered prefix that was not applied"),
            &["com.example.b (registered for phone) was not applied"],
        );

        let plain = signed(None);
        let said = serving("phone", true, Some(&plain), Some("ZZTEAM0009"), None);
        assert_eq!(said.prefix.as_deref(), Some(DEFAULT_BUNDLE_PREFIX));
        all_in(
            &said.note.expect("a team that was not applied"),
            &[BUILT_BY, "--team ZZTEAM0009 was not applied"],
        );

        let said = serving("phone", true, Some(&was), None, None);
        assert_eq!(said.prefix.as_deref(), Some("com.example.a"));
        all_in(
            &said.note.expect("the project's ids were not applied"),
            &[&format!(
                "the project's own ids ({DEFAULT_BUNDLE_PREFIX}) were not applied"
            )],
        );
    }

    #[test]
    fn a_runner_built_as_asked_gets_no_line() {
        let was = signed(Some("com.example.a"));
        let as_built = Serving {
            prefix: Some("com.example.a".into()),
            note: None,
        };
        assert_eq!(
            serving(
                "phone",
                true,
                Some(&was),
                Some(BUILT_BY),
                Some(&flag("com.example.a"))
            ),
            as_built
        );
        // no --team is a team the command did not name
        assert_eq!(
            serving(
                "phone",
                true,
                Some(&was),
                None,
                Some(&flag("com.example.a"))
            ),
            as_built
        );
        let plain = Serving {
            prefix: Some(DEFAULT_BUNDLE_PREFIX.into()),
            note: None,
        };
        assert_eq!(
            serving("phone", true, Some(&signed(None)), None, None),
            plain
        );
        assert_eq!(serving("sim", false, None, None, None), plain);
    }

    #[test]
    fn a_phone_with_no_record_of_its_build_has_a_prefix_nothing_says() {
        let said = serving("phone", true, None, None, Some(&flag("com.example.b")));
        assert_eq!(said.prefix, None, "a prefix nothing recorded was named");
        all_in(
            &said.note.expect("a line says why"),
            &["phone", "no record of how the runner"],
        );
    }
}
