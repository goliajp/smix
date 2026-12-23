//! What an xcodebuild log says when the runner could not be signed for a
//! physical device, could not be installed on it, or the device would not
//! run it.
//!
//! Pure functions over the log text: nothing here asks the device.

/// An application identifier as iOS prints it: the signing team, then the
/// bundle id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppIdentifier {
    pub(crate) team: String,
    pub(crate) bundle_id: String,
}

/// An install the device refused because the app already on it was signed
/// by another team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallRejection {
    /// What this build was signed as.
    pub(crate) built: AppIdentifier,
    /// What the device already has.
    pub(crate) installed: AppIdentifier,
}

const INSTALLED: &str = "installed application's";

fn first_identifier(text: &str) -> Option<AppIdentifier> {
    let (_, rest) = text.split_once('(')?;
    let (inside, _) = rest.split_once(')')?;
    let (team, bundle_id) = inside.split_once('.')?;
    (!team.is_empty() && !bundle_id.is_empty()).then(|| AppIdentifier {
        team: team.to_string(),
        bundle_id: bundle_id.to_string(),
    })
}

/// The two application identifiers of a refused upgrade, read off the line
/// iOS writes about it.
pub(crate) fn install_rejection(log: &str) -> Option<InstallRejection> {
    log.lines()
        .filter(|l| l.contains("application-identifier") && l.contains("rejecting upgrade"))
        .find_map(|l| {
            let (before, after) = l.split_once(INSTALLED)?;
            Some(InstallRejection {
                built: first_identifier(before)?,
                installed: first_identifier(after)?,
            })
        })
}

/// The runner's other app, given one of the two it installs.
fn sibling(bundle_id: &str) -> Option<String> {
    const TESTS: &str = ".SmixRunnerUITests.xctrunner";
    const APP: &str = ".SmixRunner";
    if let Some(prefix) = bundle_id.strip_suffix(TESTS) {
        return Some(format!("{prefix}{APP}"));
    }
    bundle_id
        .strip_suffix(APP)
        .map(|prefix| format!("{prefix}{TESTS}"))
}

fn rejection_sentence(r: &InstallRejection, device: &str) -> String {
    let other = sibling(&r.installed.bundle_id).map_or_else(String::new, |other| {
        format!(" The runner is two apps; if {other} is on the device too, remove it the same way.")
    });
    format!(
        "{device} already has a runner signed by team {installed_team} \
         ({installed_id}), and this build is signed by team {built_team} under the same \
         bundle id, so iOS refused to install over it. smix does not remove it for you. \
         Two ways out:\n  \
         1. sign the runner under bundle ids of your own team: add \
         `--runner-bundle-prefix <PREFIX>` to `smix runner up` (a reverse-DNS prefix \
         your team may register, such as com.example.team), or record it for the device \
         with `smix sim register <ALIAS> --device {device} --kind physical-ios \
         --runner-bundle-prefix <PREFIX>`\n  \
         2. remove the installed runner: `smix sim uninstall --device {device} --app \
         {installed_id}`. On a physical device that is a destructive action, refused \
         until `smix sim allow-destructive --device {device}` has been run once; \
         `smix sim revoke-destructive --device {device}` takes that back.{other}",
        installed_team = r.installed.team,
        installed_id = r.installed.bundle_id,
        built_team = r.built.team,
    )
}

/// What xcodebuild writes when it cannot sign a target for a device.
const SIGNING_FAILURES: [&str; 4] = [
    "requires a provisioning profile",
    "No profiles for",
    "Failed to register bundle identifier",
    "requires a development team",
];

/// The log's signing errors, each once, in the order written.
fn signing_errors(log: &str) -> Vec<&str> {
    let mut seen: Vec<&str> = Vec::new();
    for line in log.lines().map(str::trim) {
        if line.contains("error:")
            && SIGNING_FAILURES.iter().any(|f| line.contains(f))
            && !seen.contains(&line)
        {
            seen.push(line);
        }
    }
    seen
}

/// Why a device build stopped, when the log says it was the signing or
/// the install: the sentence to lead the failure with.
pub(crate) fn cause(log: &str, device: &str) -> Option<String> {
    if let Some(rejection) = install_rejection(log) {
        return Some(rejection_sentence(&rejection, device));
    }
    let errors = signing_errors(log);
    if errors.is_empty() {
        return None;
    }
    Some(format!(
        "xcodebuild could not sign the runner for {device}:\n{}\n\
         The bundle ids it signs are `<PREFIX>.SmixRunner` and \
         `<PREFIX>.SmixRunnerUITests`, where the prefix is `--runner-bundle-prefix` on \
         `smix runner up` or the device's registered one, and {default} when neither is \
         given: a team that cannot register ids under {default} needs a prefix of its own.",
        errors.join("\n"),
        default = crate::runner::DEFAULT_BUNDLE_PREFIX,
    ))
}

/// What the device is waiting for, if `xcodebuild` said so.
///
/// A locked phone does not fail a build — it parks it. `xcodebuild`
/// writes `Run Destination Preflight: The destination is not ready` and
/// then waits, so a caller polling `/health` sees nothing at all until
/// the timeout, and the one sentence that would have taken a second to
/// act on ("Unlock panda's iphone to Continue") stays in a file nobody
/// was told to open.
pub(crate) fn preflight_block(log: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(log).ok()?;
    if !text.contains("Run Destination Preflight") {
        return None;
    }
    // `NSLocalizedRecoverySuggestion=` carries the sentence written for
    // a person; the quoted error description is the terse version.
    let suggestion = text.find("NSLocalizedRecoverySuggestion=").map(|at| {
        let rest = &text[at + "NSLocalizedRecoverySuggestion=".len()..];
        let end = rest.find(", DVT").or_else(|| rest.find('\n')).unwrap_or(0);
        rest[..end].trim().to_string()
    });
    suggestion
        .filter(|s| !s.is_empty())
        .or_else(|| Some("the destination is not ready".to_string()))
}

/// What the test runner on a phone says when it gave up turning on
/// automation mode, which a phone with UI Automation off in its developer
/// settings does: the line, as written.
pub(crate) fn automation_mode_timed_out(log: &str) -> Option<&str> {
    log.lines()
        .map(str::trim)
        .find(|l| l.contains("Timed out while enabling automation mode"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "00000000-0000000000000C11";

    /// Apple's sentence as it is known from a report, with made-up teams:
    /// not captured from a device log. A file, so that a stand-in
    /// `xcodebuild` can print the same text.
    fn reconstructed_rejection_log() -> &'static str {
        include_str!("../tests/data/a-refused-install.txt")
    }

    /// What a phone's xcodebuild ends with when the test runner gave up
    /// turning on automation mode: the line as reported from a device, in
    /// made-up surroundings, not captured from a log.
    fn automation_mode_log() -> &'static str {
        include_str!("../tests/data/automation-mode-timed-out.txt")
    }

    #[test]
    fn a_runner_that_gave_up_turning_on_automation_mode_is_named_by_its_line() {
        assert_eq!(
            automation_mode_timed_out(automation_mode_log()),
            Some(
                "The test runner failed to initialize for UI testing. (Underlying Error: \
                 Timed out while enabling automation mode.)"
            )
        );
        for log in [
            "",
            "** TEST FAILED **\n",
            reconstructed_rejection_log(),
            "The test runner failed to initialize for UI testing.\n",
        ] {
            assert_eq!(automation_mode_timed_out(log), None, "{log:?}");
        }
    }

    #[test]
    fn a_refused_upgrade_gives_both_application_identifiers() {
        let found = install_rejection(reconstructed_rejection_log());
        let id = |team: &str| AppIdentifier {
            team: team.into(),
            bundle_id: "dev.smix.SmixRunnerUITests.xctrunner".into(),
        };
        assert_eq!(
            found,
            Some(InstallRejection {
                built: id("ZZTEAM0002"),
                installed: id("ZZTEAM0001"),
            })
        );
    }

    #[test]
    fn the_sentence_names_both_teams_and_both_ways_out() {
        let said = cause(reconstructed_rejection_log(), DEVICE).expect("a refused upgrade");
        for part in [
            "already has a runner signed by team ZZTEAM0001",
            "this build is signed by team ZZTEAM0002",
            "--runner-bundle-prefix <PREFIX>",
            "smix sim uninstall --device 00000000-0000000000000C11 --app \
             dev.smix.SmixRunnerUITests.xctrunner",
            "smix sim allow-destructive --device 00000000-0000000000000C11",
            "smix does not remove it for you",
            "if dev.smix.SmixRunner is on the device too",
        ] {
            assert!(said.contains(part), "{part:?} missing from: {said}");
        }
    }

    #[test]
    fn an_early_exit_leads_with_the_refused_install() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("runner.log");
        std::fs::write(&log, reconstructed_rejection_log()).unwrap();
        let said = crate::runner_log::early_exit(&log, 25, DEVICE);
        assert!(
            said.starts_with("00000000-0000000000000C11 already has a runner signed by team"),
            "{said}"
        );
        assert!(said.contains("log tail:\n"), "{said}");
    }

    #[test]
    fn a_log_without_a_refused_upgrade_gives_none() {
        for log in [
            "",
            "** TEST FAILED **\n",
            "note: application-identifier (A.b) checked\n",
            // the words without the two identifiers
            "application-identifier mismatch with installed application's; rejecting upgrade\n",
        ] {
            assert_eq!(install_rejection(log), None, "{log:?}");
        }
    }

    #[test]
    fn a_signing_error_points_at_the_prefix_once() {
        let line = "/x/SmixRunner.xcodeproj: error: \"SmixRunnerUITests\" requires a \
                    provisioning profile. Select a provisioning profile in the Signing & \
                    Capabilities editor. (in target 'SmixRunnerUITests' from project \
                    'SmixRunner')";
        let said = cause(&format!("{line}\n{line}\n** TEST FAILED **\n"), DEVICE)
            .expect("a signing failure");
        assert_eq!(said.matches(line).count(), 1, "{said}");
        assert_eq!(said.matches("--runner-bundle-prefix").count(), 1, "{said}");
        assert!(
            said.contains("could not sign the runner for 00000000-"),
            "{said}"
        );
    }

    #[test]
    fn a_failure_that_is_not_about_signing_is_left_alone() {
        let log = "/x/T.swift:1: error: -[T test_runForever] : something else broke\n\
                   error: cannot find 'Foo' in scope\n";
        assert_eq!(cause(log, DEVICE), None);
    }
}
