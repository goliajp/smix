//! The `xcodebuild` command line a runner session is started with.

use std::path::Path;

/// What kind of thing the runner is being built for.
///
/// An enum rather than a pair of optional arguments, so the combination
/// that makes no sense — a simulator with a signing team — cannot be
/// written. A simulator build is unsigned; a device build is nothing
/// without a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerTarget<'a> {
    /// A simulator of any platform. Unsigned, named by id alone.
    Simulator,
    /// A physical device: signed by `team`, and `platform=iOS`.
    Physical {
        /// Apple developer team id.
        team: &'a str,
        /// What the runner's bundle ids start with, when the caller's
        /// team signs it under ids of its own. `None` keeps the
        /// project's default.
        bundle_prefix: Option<&'a str>,
    },
}

/// The build setting every runner target's bundle id starts with.
pub const BUNDLE_PREFIX_SETTING: &str = "SMIX_RUNNER_BUNDLE_PREFIX";

/// What that setting is in the project when nothing overrides it.
pub use smix_simctl::registry::DEFAULT_RUNNER_BUNDLE_PREFIX as DEFAULT_BUNDLE_PREFIX;

/// argv for the runner session (after the `xcodebuild` word itself).
/// The 2.x face: a simulator destination, which is what every caller
/// meant before physical devices existed.
#[must_use]
pub fn xcodebuild_argv(project: &Path, udid: &str) -> Vec<String> {
    xcodebuild_argv_for(project, udid, RunnerTarget::Simulator)
}

/// The xcodebuild invocation for a runner build, with the device world
/// said explicitly — `platform=iOS,id=…` plus the signing team for a
/// phone, the simulator destination otherwise.
#[must_use]
pub fn xcodebuild_argv_for(project: &Path, udid: &str, target: RunnerTarget<'_>) -> Vec<String> {
    // Only a simulator has a runtime to pick the scheme by; simctl does not
    // list a phone, so asking about one costs a device listing for nothing.
    let scheme = match target {
        RunnerTarget::Simulator => crate::runner_scheme::for_device(udid),
        RunnerTarget::Physical { .. } => crate::runner_scheme::PHONE,
    };
    argv_with_scheme(project, udid, scheme, target)
}

/// The same command line with the scheme already chosen, so it can be
/// read without listing devices.
pub(super) fn argv_with_scheme(
    project: &Path,
    udid: &str,
    scheme: &str,
    target: RunnerTarget<'_>,
) -> Vec<String> {
    // Per-udid `-derivedDataPath`: two xcodebuilds of one project under the
    // shared DerivedData root contend on an operation-queue lock, and the
    // second sim can hang for 5min+ before failing.
    let derived = format!(".smix/runner/derived-data-{udid}");
    let mut argv = vec![
        "test".into(),
        "-project".into(),
        project.display().to_string(),
        "-scheme".into(),
        scheme.into(),
        "-destination".into(),
        // A simulator is named by id alone, so xcodebuild reads its
        // platform (iOS, visionOS, tvOS) from the device. A phone keeps
        // `platform=iOS`: named as a simulator, xcodebuild looks for one
        // with a phone's udid, finds nothing, and reports a destination
        // error that says nothing about signing or the device being physical.
        match target {
            RunnerTarget::Simulator => format!("id={udid}"),
            RunnerTarget::Physical { .. } => format!("platform=iOS,id={udid}"),
        },
        "-derivedDataPath".into(),
        derived,
        // Stopping a runner is an interrupt, and an interrupted run would
        // otherwise start `simctl diagnose` and wait for it before exiting.
        "-collect-test-diagnostics".into(),
        "never".into(),
    ];
    if let RunnerTarget::Physical {
        team,
        bundle_prefix,
    } = target
    {
        // The three together are what makes an unconfigured checkout build
        // for a phone: the team says who signs, the flag lets Xcode create
        // or update the profile rather than failing on a device it has not
        // seen, and the style says the targets are signed automatically.
        // The project sets no style, and Xcode 27 then takes the test
        // target as manually signed: it asks for a provisioning profile
        // by name and stops before compiling.
        argv.push(format!("DEVELOPMENT_TEAM={team}"));
        argv.push("CODE_SIGN_STYLE=Automatic".into());
        argv.push("-allowProvisioningUpdates".into());
        // One setting moves every target: PRODUCT_BUNDLE_IDENTIFIER= here
        // would give the app and the test bundle the same id.
        if let Some(prefix) = bundle_prefix {
            argv.push(format!("{BUNDLE_PREFIX_SETTING}={prefix}"));
        }
    }
    argv
}
