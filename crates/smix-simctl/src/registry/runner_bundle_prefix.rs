//! The prefix an iOS runner's bundle ids are signed under on a physical
//! iPhone: what one may look like, and which devices may carry one.

use super::DeviceKind;

/// Take `raw` as a bundle id prefix, or say why it is not one.
///
/// A reverse-DNS string: at least two segments of ASCII letters, digits
/// and hyphens, separated by single dots. The value goes onto an
/// xcodebuild command line as a build setting and into two bundle ids.
///
/// # Errors
///
/// The sentence to show the caller, naming the value and the rule.
pub fn runner_bundle_prefix(raw: &str) -> Result<String, String> {
    let segments: Vec<&str> = raw.split('.').collect();
    let well_formed = segments.len() >= 2
        && segments
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    if well_formed {
        return Ok(raw.to_string());
    }
    Err(format!(
        "{raw:?} is not a bundle id prefix. --runner-bundle-prefix takes a reverse-DNS \
         string such as com.example.team: two or more segments of ASCII letters, digits \
         and hyphens, separated by single dots, with no dot at either end. The runner is \
         then signed as <PREFIX>.SmixRunner and <PREFIX>.SmixRunnerUITests."
    ))
}

/// What the runner's bundle ids start with when no prefix is given: the
/// runner project's own default.
pub const DEFAULT_RUNNER_BUNDLE_PREFIX: &str = "dev.smix";

/// Why a device of `kind` cannot carry a runner bundle id prefix, when it
/// cannot. Only a physical iPhone's runner is signed.
#[must_use]
pub fn runner_bundle_prefix_refusal(kind: DeviceKind) -> Option<String> {
    match kind {
        DeviceKind::PhysicalIos => None,
        DeviceKind::Simulator => Some(format!(
            "--runner-bundle-prefix applies to a physical iPhone only: a simulator's \
             runner is built unsigned, so its bundle ids stay \
             {DEFAULT_RUNNER_BUNDLE_PREFIX}.SmixRunner and \
             {DEFAULT_RUNNER_BUNDLE_PREFIX}.SmixRunnerUITests."
        )),
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => Some(
            "--runner-bundle-prefix applies to a physical iPhone only: the Android \
             runner is an APK with a fixed package name, and no Xcode project is built \
             for it."
                .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reverse_dns_string_is_taken_as_written() {
        for ok in ["com.example", "com.example.team", "io.my-team.qa2", "A.b"] {
            assert_eq!(runner_bundle_prefix(ok).as_deref(), Ok(ok));
        }
    }

    #[test]
    fn anything_else_is_refused_by_name() {
        let refused = [
            "",
            "com",
            ".com.example",
            "com.example.",
            "com..example",
            "com.exa mple",
            "com.example/team",
            "com.exämple",
            "com.example_team",
            "com.$(X)",
        ];
        for bad in refused {
            let why = runner_bundle_prefix(bad).expect_err(bad);
            assert!(why.contains(&format!("{bad:?}")), "{why}");
            assert!(why.contains("--runner-bundle-prefix"), "{why}");
        }
        assert_eq!(refused.len(), 10);
    }

    #[test]
    fn only_a_physical_iphone_may_carry_one() {
        let refused: Vec<DeviceKind> = DeviceKind::ALL
            .into_iter()
            .filter(|k| runner_bundle_prefix_refusal(*k).is_some())
            .collect();
        assert_eq!(
            refused,
            [
                DeviceKind::Simulator,
                DeviceKind::Emulator,
                DeviceKind::PhysicalAndroid
            ]
        );
    }
}
