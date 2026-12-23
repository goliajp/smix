//! What the arguments of one process say about an `xcodebuild` session.

/// The `xcodebuild` options that take a value as the argument after them,
/// from `xcodebuild -help` and the usage lines above it, Xcode 27.2
/// (27B52). The value may itself be the word `test`.
///
/// An option missing here can make a build read as a session; one too many
/// can only leave a session unnamed, and nothing is signalled then.
const TAKES_A_VALUE: [&str; 83] = [
    "-arch",
    "-architecture",
    "-architectureVariant",
    "-archivePath",
    "-authenticationKeyID",
    "-authenticationKeyIssuerID",
    "-authenticationKeyPath",
    "-buildVersion",
    "-clonedSourcePackagesDirPath",
    "-codesizeProfileOutputDir",
    "-collect-test-diagnostics",
    "-configuration",
    "-convert-project",
    "-default-test-execution-time-allowance",
    "-defaultLanguage",
    "-defaultPackageRegistryURL",
    "-deleteComponent",
    "-derivedDataPath",
    "-destination",
    "-destination-timeout",
    "-downloadComponent",
    "-downloadPlatform",
    "-enableAddressSanitizer",
    "-enableCodeCoverage",
    "-enableCodesizeProfile",
    "-enablePerformanceTestsDiagnostics",
    "-enableThreadSanitizer",
    "-enableUndefinedBehaviorSanitizer",
    "-exportLanguage",
    "-exportOptionsPlist",
    "-exportPath",
    "-find-executable",
    "-find-library",
    "-framework",
    "-headers",
    "-importComponent",
    "-importPath",
    "-importPlatform",
    "-jobs",
    "-library",
    "-localizationPath",
    "-maximum-concurrent-test-device-destinations",
    "-maximum-concurrent-test-simulator-destinations",
    "-maximum-parallel-testing-workers",
    "-maximum-test-execution-time-allowance",
    "-modelCode",
    "-only-test-configuration",
    "-only-testing",
    "-osVersion",
    "-output",
    "-packageAuthorizationProvider",
    "-packageCachePath",
    "-packageDependencySCMToRegistryTransformation",
    "-packageFingerprintPolicy",
    "-packageSigningEntityPolicy",
    "-parallel-testing-enabled",
    "-parallel-testing-worker-count",
    "-platform",
    "-project",
    "-resultBundlePath",
    "-resultBundleVersion",
    "-resultStreamPath",
    "-scheme",
    "-scmProvider",
    "-sdk",
    "-showComponent",
    "-skip-test-configuration",
    "-skip-testing",
    "-target",
    "-test-enumeration-format",
    "-test-enumeration-output-path",
    "-test-enumeration-style",
    "-test-iterations",
    "-test-repetition-relaunch-enabled",
    "-test-timeouts-enabled",
    "-testLanguage",
    "-testPlan",
    "-testProductsPath",
    "-testRegion",
    "-toolchain",
    "-workspace",
    "-xcconfig",
    "-xctestrun",
];

/// Whether a process's arguments, its program first, are an `xcodebuild`
/// asked to run tests, which is what keeps a runner up, on `udid`. A build
/// of the same scheme drives nothing, nor does `test -enumerate-tests`,
/// which lists the tests and runs none, and a shell, `pgrep` or `log` run
/// with those words is another program.
///
/// `runner up` puts the device in `-destination id=<UDID>`, which is the
/// only place the session names it: the port arrives as an environment
/// variable, and macOS does not let one process read another's.
pub(super) fn drives(args: &[String], udid: &str) -> bool {
    let mut args = args.iter().map(String::as_str);
    if args.next().and_then(|a| a.rsplit('/').next()) != Some("xcodebuild") {
        return false;
    }
    let id = format!("id={udid}");
    let (mut tests, mut named, mut lists) = (false, false, false);
    while let Some(arg) = args.next() {
        if TAKES_A_VALUE.contains(&arg) {
            let value = args.next();
            named |=
                arg == "-destination" && value.is_some_and(|v| v.split(',').any(|part| part == id));
        } else {
            tests |= matches!(arg, "test" | "test-without-building");
            lists |= arg == "-enumerate-tests";
        }
    }
    tests && named && !lists
}

#[cfg(test)]
mod tests {
    use super::{TAKES_A_VALUE, drives};
    use crate::runner::RunnerTarget;
    use std::path::Path;

    const UDID: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn xcodebuild_session_matched_by_the_sim_it_drives() {
        let mut mine = argv(&["/Applications/Xcode 27.app/Contents/Developer/usr/bin/xcodebuild"]);
        mine.extend(crate::runner::xcodebuild_argv_for(
            Path::new("/r/SmixRunner.xcodeproj"),
            UDID,
            // the scheme is read off this machine's devices for a simulator
            RunnerTarget::Physical {
                team: "TEAM",
                bundle_prefix: None,
            },
        ));
        assert!(drives(&mine, UDID), "{mine:?}");
        let other = "FFC57DAE-4B26-4B0C-9FAD-4F5735C0C2B1";
        assert!(!drives(&mine, other), "{mine:?}");
        let by_platform = format!("platform=iOS Simulator,id={UDID}");
        let by_id = format!("id={UDID}");
        for destination in [by_platform, by_id] {
            for action in ["test", "test-without-building"] {
                let named = argv(&["xcodebuild", action, "-destination", &destination]);
                assert!(drives(&named, UDID), "{named:?}");
            }
        }
    }

    // red when an `xcodebuild` that only builds, or only lists the tests, is
    // taken for a session
    #[test]
    fn a_build_for_the_same_device_is_not_a_session() {
        let id = format!("id={UDID}");
        for only_named in [
            &["build"][..],
            &[],
            &["build-for-testing"],
            &["build", "-project", "/work/test/SmixRunner.xcodeproj"],
            &["build", "-scheme", "SmixRunner-test"],
            &["test", "-enumerate-tests"],
            &[
                "test-without-building",
                "-enumerate-tests",
                "-test-enumeration-style",
                "flat",
            ],
        ] {
            let mut args = argv(&["xcodebuild", "-destination", &id]);
            args.extend(argv(only_named));
            assert!(!drives(&args, UDID), "{args:?}");
        }
    }

    // red when the value of any option that takes one is read as the action
    #[test]
    fn a_value_named_test_is_not_the_action() {
        let id = format!("id={UDID}");
        for option in TAKES_A_VALUE {
            let mut args = argv(&["xcodebuild", "build-for-testing", "-destination", &id]);
            args.extend(argv(&[option, "test"]));
            assert!(!drives(&args, UDID), "{args:?}");
            args.push("test".into());
            assert!(drives(&args, UDID), "{args:?}");
        }
        for option in ["-testProductsPath", "-only-testing", "-skip-testing"] {
            assert!(TAKES_A_VALUE.contains(&option), "{option}");
        }
    }

    /// Something else naming the same sim must not be swept: a teardown only
    /// ever signals the session itself.
    #[test]
    fn a_command_that_only_names_the_session_is_not_the_session() {
        let session = format!("xcodebuild test -scheme SmixRunner -destination id={UDID}");
        for args in [
            argv(&["/bin/sh", "-c", &session]),
            // a wrapper that takes the command as arguments of its own
            argv(&[
                "/bin/sh",
                "wrap",
                "xcodebuild",
                "test",
                "-destination",
                &format!("id={UDID}"),
            ]),
            argv(&["pgrep", "-f", &format!("xcodebuild.*SmixRunner.*id={UDID}")]),
            argv(&["/usr/bin/log", "stream", "--predicate", &session]),
            argv(&["xcodebuild", "test", &format!("id={UDID}")]),
            Vec::new(),
        ] {
            assert!(!drives(&args, UDID), "{args:?}");
        }
    }
}
