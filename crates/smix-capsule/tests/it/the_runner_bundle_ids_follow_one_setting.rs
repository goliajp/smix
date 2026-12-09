//! Every runner target's bundle id is written through one build setting,
//! in the project description and in the checked-in project alike, so one
//! value on the xcodebuild command line moves all of them together.

use smix_capsule::runner::{BUNDLE_PREFIX_SETTING, DEFAULT_BUNDLE_PREFIX};
use std::path::Path;

fn runner_file(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../swift-bridge")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What follows `key` on each line that carries it, without quotes or `;`.
fn values<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(key))
        .map(|v| v.trim_end_matches(';').trim_matches('"'))
        .collect()
}

fn suffixes<'a>(ids: &[&'a str]) -> Result<Vec<&'a str>, String> {
    let through = format!("$({BUNDLE_PREFIX_SETTING})");
    ids.iter()
        .map(|id| {
            id.strip_prefix(through.as_str())
                .ok_or_else(|| format!("{id} is not written through {through}"))
        })
        .collect()
}

#[test]
fn the_project_description_writes_every_bundle_id_through_the_prefix() {
    let yml = runner_file("project.yml");
    let ids = values(&yml, "PRODUCT_BUNDLE_IDENTIFIER: ");
    assert_eq!(
        suffixes(&ids),
        Ok(vec![
            ".SmixRunner",
            ".SmixRunnerUITests",
            ".SmixRunner.watch",
            ".SmixRunnerUITests.watch",
        ])
    );
    assert_eq!(
        values(&yml, &format!("{BUNDLE_PREFIX_SETTING}: ")),
        [DEFAULT_BUNDLE_PREFIX]
    );
}

#[test]
fn the_checked_in_project_writes_every_bundle_id_through_the_prefix() {
    let pbx = runner_file("SmixRunner.xcodeproj/project.pbxproj");
    let ids = values(&pbx, "PRODUCT_BUNDLE_IDENTIFIER = ");
    let mut found = suffixes(&ids);
    if let Ok(found) = &mut found {
        found.sort_unstable();
    }
    // four targets, a Debug and a Release configuration each
    assert_eq!(
        found,
        Ok(vec![
            ".SmixRunner",
            ".SmixRunner",
            ".SmixRunner.watch",
            ".SmixRunner.watch",
            ".SmixRunnerUITests",
            ".SmixRunnerUITests",
            ".SmixRunnerUITests.watch",
            ".SmixRunnerUITests.watch",
        ])
    );
    // the project's own Debug and Release
    assert_eq!(
        values(&pbx, &format!("{BUNDLE_PREFIX_SETTING} = ")),
        [DEFAULT_BUNDLE_PREFIX, DEFAULT_BUNDLE_PREFIX]
    );
}
