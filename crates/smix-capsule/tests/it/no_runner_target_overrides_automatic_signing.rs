//! A build for a phone signs every runner target automatically because the
//! xcodebuild command line says `CODE_SIGN_STYLE=Automatic`, and nothing in
//! the shipped project may contradict it: a target that names a manual
//! style, a provisioning profile or a particular certificate is still
//! signed manually or refused as conflicting, whatever the command line
//! says, and xcodebuild stops with `"SmixRunnerUITests" requires a
//! provisioning profile`.

use super::standins::{CASE, RECORDS_AND_LISTS, bring_up_in, executable, listing, xcrun_calls};
use smix_capsule::runner::{RunnerTarget, xcodebuild_argv_for};
use std::path::Path;

fn runner_file(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../swift-bridge")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The identities automatic signing picks itself: a name of a kind of
/// certificate, not of one certificate.
const ANY_DEVELOPMENT_IDENTITY: [&str; 2] = ["iPhone Developer", "Apple Development"];

/// Why `key = value` keeps a target from being signed automatically, or
/// `None`. A key may carry a condition, `CODE_SIGN_IDENTITY[sdk=iphoneos*]`.
fn defeats_automatic(key: &str, value: &str) -> Option<String> {
    let key = key.trim().trim_matches('"');
    let name = key.split('[').next().unwrap_or(key);
    let value = value.trim().trim_end_matches(';').trim().trim_matches('"');
    let refused = match name {
        "CODE_SIGN_STYLE" | "ProvisioningStyle" => value != "Automatic",
        "CODE_SIGN_IDENTITY" => !ANY_DEVELOPMENT_IDENTITY.contains(&value),
        _ => name.starts_with("PROVISIONING_PROFILE"),
    };
    refused.then(|| format!("{key} = {value}"))
}

/// Each `buildSettings = { … }` block of the project, its lines trimmed.
fn build_settings_blocks(pbx: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut open: Option<Vec<&str>> = None;
    for line in pbx.lines().map(str::trim) {
        match open.as_mut() {
            // the settings hold arrays, `( … );`, and no dictionary, so the
            // first `};` closes the block
            Some(block) if line == "};" => blocks.push(std::mem::take(block)),
            Some(block) => block.push(line),
            None => {}
        }
        if line == "};" {
            open = None;
        }
        if line == "buildSettings = {" {
            open = Some(Vec::new());
        }
    }
    blocks
}

fn refusals_in_pbx(pbx: &str) -> Vec<String> {
    pbx.lines()
        .filter_map(|l| l.trim().split_once(" = "))
        .filter_map(|(k, v)| defeats_automatic(k, v))
        .collect()
}

#[test]
fn the_judgment_refuses_a_manual_style_a_named_profile_and_a_named_certificate() {
    for (key, value) in [
        ("CODE_SIGN_STYLE", "Manual;"),
        ("ProvisioningStyle", "Manual;"),
        ("PROVISIONING_PROFILE_SPECIFIER", "\"Smix Runner Dev\";"),
        ("PROVISIONING_PROFILE", "0f0f0f0f-made-up;"),
        (
            "\"CODE_SIGN_IDENTITY[sdk=iphoneos*]\"",
            "\"iPhone Distribution\";",
        ),
        (
            "CODE_SIGN_IDENTITY",
            "\"Apple Development: A Person (ZZTEAM0001)\";",
        ),
    ] {
        assert!(
            defeats_automatic(key, value).is_some(),
            "{key} = {value} was let through"
        );
    }
    for (key, value) in [
        ("CODE_SIGN_STYLE", "Automatic;"),
        ("CODE_SIGN_IDENTITY", "\"iPhone Developer\";"),
        (
            "PRODUCT_BUNDLE_IDENTIFIER",
            "\"$(SMIX_RUNNER_BUNDLE_PREFIX).SmixRunner\";",
        ),
    ] {
        assert_eq!(defeats_automatic(key, value), None, "{key} = {value}");
    }
}

#[test]
fn no_configuration_of_the_checked_in_project_overrides_automatic_signing() {
    let pbx = runner_file("SmixRunner.xcodeproj/project.pbxproj");
    let blocks = build_settings_blocks(&pbx);
    // the project's own configurations and every target's, Debug and Release
    let targets = pbx.matches("isa = PBXNativeTarget;").count();
    let configurations = pbx.matches("isa = XCBuildConfiguration;").count();
    assert_eq!(
        targets, 4,
        "the runner app, its tests, and both for the watch"
    );
    assert_eq!(configurations, 2 * (targets + 1));
    assert_eq!(
        blocks.len(),
        configurations,
        "a block was not read: {blocks:#?}"
    );
    let test_bundles = blocks
        .iter()
        .filter(|b| b.iter().any(|l| l.starts_with("TEST_TARGET_NAME = ")))
        .count();
    assert_eq!(test_bundles, 4, "both test targets, Debug and Release");

    let mut refused = Vec::new();
    for block in &blocks {
        refused.extend(
            block
                .iter()
                .filter_map(|l| l.split_once(" = "))
                .filter_map(|(k, v)| defeats_automatic(k, v)),
        );
    }
    assert_eq!(refused, Vec::<String>::new());
    // target attributes and anything outside a block are read the same way
    assert_eq!(refusals_in_pbx(&pbx), Vec::<String>::new());
}

#[test]
fn the_project_description_overrides_no_signing_either() {
    let yml = runner_file("project.yml");
    let refused: Vec<String> = yml
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.trim().split_once(": "))
        .filter_map(|(k, v)| defeats_automatic(k, v))
        .collect();
    assert_eq!(refused, Vec::<String>::new());
}

const SIMULATOR: &str = "0F0F0F0F-1111-2222-3333-5555AAAA0C11";

/// The command line of a build for a simulator takes its scheme from the
/// machine's simulator listing, so it is made in a process whose `xcrun`
/// is a stand-in: the first listing of a host that just came up can take
/// the whole minute smix waits for it.
#[test]
fn only_a_build_for_a_phone_says_how_its_targets_are_signed() {
    if std::env::var_os(CASE).is_some() {
        return the_signing_of_each_target();
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    executable(&root.join("xcrun"), RECORDS_AND_LISTS);
    std::fs::write(root.join("xcrun.lists"), listing(SIMULATOR)).expect("what the listing says");
    let name = "no_runner_target_overrides_automatic_signing::\
                only_a_build_for_a_phone_says_how_its_targets_are_signed";
    let said = bring_up_in(root, name, "signing", &[]);
    assert!(said.contains("1 passed"), "{said}");
    // one listing, for the simulator: a phone is not looked for in it
    assert_eq!(xcrun_calls(root), ["simctl list devices -j"], "{said}");
}

fn the_signing_of_each_target() {
    let project = Path::new("SmixRunner.xcodeproj");
    let phone = RunnerTarget::Physical {
        team: "ZZTEAM0002",
        bundle_prefix: None,
    };
    let signing = |argv: Vec<String>| -> Vec<String> {
        argv.into_iter()
            .filter(|a| a.starts_with("CODE_SIGN") || a.starts_with("DEVELOPMENT_TEAM"))
            .collect()
    };
    assert_eq!(
        signing(xcodebuild_argv_for(
            project,
            "00008999-000A11C0FFEE003E",
            phone
        )),
        ["DEVELOPMENT_TEAM=ZZTEAM0002", "CODE_SIGN_STYLE=Automatic"]
    );
    assert_eq!(
        signing(xcodebuild_argv_for(
            project,
            SIMULATOR,
            RunnerTarget::Simulator
        )),
        Vec::<String>::new()
    );
}
