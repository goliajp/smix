use super::*;
use std::path::Path;

const SIM: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";
const PHONE: &str = "00008120-001410C11A42201E";

fn argv_for(udid: &str, target: RunnerTarget<'_>) -> Vec<String> {
    xcodebuild_argv_for(Path::new("/repo/SmixRunner.xcodeproj"), udid, target)
}

#[test]
fn a_simulator_build_is_unchanged_and_unsigned() {
    // Every existing caller lands here. If this drifts, a working
    // setup breaks for a feature it never asked for.
    let argv = argv_for(SIM, RunnerTarget::Simulator);
    assert!(argv.iter().any(|a| a == &format!("id={SIM}")));
    assert!(
        !argv.iter().any(|a| a.starts_with("DEVELOPMENT_TEAM")),
        "a simulator build needs no signing team: {argv:?}"
    );
    assert!(!argv.iter().any(|a| a == "-allowProvisioningUpdates"));
    assert!(
        !argv.iter().any(|a| a.starts_with("CODE_SIGN")),
        "a simulator build says nothing about signing: {argv:?}"
    );
}

#[test]
fn neither_build_collects_diagnostics_when_interrupted() {
    // An interrupted test run otherwise starts `simctl diagnose`, waits
    // for it before exiting, and leaves it running if killed meanwhile.
    for argv in [
        argv_for(SIM, RunnerTarget::Simulator),
        argv_for(PHONE, RunnerTarget::Physical { team: "ABCDE12345" }),
    ] {
        let at = argv
            .iter()
            .position(|a| a == "-collect-test-diagnostics")
            .unwrap_or_else(|| panic!("no -collect-test-diagnostics in {argv:?}"));
        assert_eq!(argv[at + 1], "never", "{argv:?}");
    }
}

#[test]
fn a_device_build_names_the_platform_the_team_and_the_flag() {
    let argv = argv_for(PHONE, RunnerTarget::Physical { team: "KF79DRC524" });
    assert!(
        argv.iter()
            .any(|a| a == &format!("platform=iOS,id={PHONE}"))
    );
    assert!(argv.iter().any(|a| a == "DEVELOPMENT_TEAM=KF79DRC524"));
    assert!(argv.iter().any(|a| a == "-allowProvisioningUpdates"));
}

#[test]
fn a_device_build_says_its_targets_are_signed_automatically() {
    // Without the style Xcode 27 stops before compiling with
    // `"SmixRunnerUITests" requires a provisioning profile`, whatever
    // the team: the project sets none, and the team alone does not
    // make a target automatically signed.
    let argv = argv_for(PHONE, RunnerTarget::Physical { team: "KF79DRC524" });
    let styles: Vec<&String> = argv
        .iter()
        .filter(|a| a.starts_with("CODE_SIGN_STYLE"))
        .collect();
    assert_eq!(styles, ["CODE_SIGN_STYLE=Automatic"], "{argv:?}");
}

#[test]
fn a_device_build_never_says_simulator() {
    // The failure this pins names neither cause: xcodebuild goes
    // looking for a simulator with a phone's udid, finds none, and
    // reports a destination error that mentions neither signing nor
    // the device being physical.
    let argv = argv_for(PHONE, RunnerTarget::Physical { team: "KF79DRC524" });
    assert!(
        !argv.iter().any(|a| a.contains("iOS Simulator")),
        "device build carries a simulator destination: {argv:?}"
    );
}

#[test]
fn the_derived_data_path_is_still_per_device() {
    // Two devices building at once would otherwise contend on one
    // DerivedData root, and the second hangs for minutes before
    // failing — the reason this path exists at all.
    let a = argv_for(SIM, RunnerTarget::Simulator);
    let b = argv_for(PHONE, RunnerTarget::Physical { team: "T" });
    let path_of = |v: &[String]| {
        let i = v.iter().position(|x| x == "-derivedDataPath").unwrap();
        v[i + 1].clone()
    };
    assert_ne!(path_of(&a), path_of(&b));
    assert!(path_of(&b).contains(PHONE));
}
