//! A runner marks a successful answer it read at one look `readOnce: true`,
//! and the host's own result says the same from the table of read-backs.
//! The two are written in three languages and nothing compares them while a
//! command runs, so this reads the runners' sources against the table.

use regex::Regex;
use smix_driver::looked::{Platform, ReadOnceAt, ReadRule, STAYS};
use std::collections::BTreeMap;
use std::path::Path;

fn source(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn pairs(pattern: &str, source: &str) -> Vec<(String, String)> {
    Regex::new(pattern)
        .expect("the pattern compiles")
        .captures_iter(source)
        .map(|found| (found[1].to_string(), found[2].to_string()))
        .collect()
}

/// Each route the Android runner answers through its rule, with how many
/// milliseconds the state it read must stay.
fn android_routes() -> BTreeMap<String, u64> {
    let rule = source("android-runner/app/src/main/kotlin/dev/smix/runner/StaysRule.kt");
    let spans: BTreeMap<_, _> = pairs(r"const val (\w+_STAYS_MS) = ([0-9_]+)\b", &rule)
        .into_iter()
        .map(|(name, ms)| (name, ms.replace('_', "").parse().expect("digits parse")))
        .collect();
    let routes = pairs(r#""(/[a-z-]+)" to (\w+_STAYS_MS)\b"#, &rule);
    assert_eq!((spans.len(), routes.len()), (5, 5), "{spans:?} {routes:?}");
    let held: BTreeMap<_, _> = routes
        .into_iter()
        .map(|(route, name)| {
            let ms = spans.get(&name);
            let ms = *ms.unwrap_or_else(|| panic!("{route}: {name} has no value"));
            (route, ms)
        })
        .collect();
    assert_eq!(held.len(), 5, "a route is named twice: {held:?}");
    held
}

/// The read-back of the table that rests on `route`'s answer.
fn row(route: &str) -> Option<ReadOnceAt> {
    match route {
        "/hide-keyboard" => Some(ReadOnceAt::HideKeyboard),
        "/window-size" => Some(ReadOnceAt::WindowSize),
        // no row: no command's `verified` rests on one of these answers alone
        "/foreground" | "/clear-text" | "/input-text" => None,
        other => panic!("{other} is a route this test does not place in the table"),
    }
}

#[test]
fn an_android_route_waits_as_long_as_the_table_says() {
    let mut judged = 0;
    for (route, ms) in android_routes() {
        let Some(at) = row(&route) else { continue };
        let want = match at.rule(Platform::Android) {
            Some(ReadRule::Once) => 0,
            Some(ReadRule::Stays) => u64::try_from(STAYS.as_millis()).expect("half a second fits"),
            rule @ (Some(ReadRule::Unruled) | None) => {
                panic!("{route}: the table says {rule:?}, which no runner route can follow")
            }
        };
        assert_eq!(ms, want, "{route} against {at:?} in the table");
        judged += 1;
    }
    assert_eq!(judged, 2);
}

#[test]
fn every_ios_hide_keyboard_success_says_read_once_where_the_table_does() {
    let route = source("swift-bridge/Sources/SmixRunnerCore/HideKeyboardRoute.swift");
    let answers = route
        .split_once("public static func outcome(")
        .and_then(|(_, rest)| rest.split_once("\n  }\n"))
        .expect("the route has the function that writes its answers")
        .0;
    let lines = |ok: &str| -> Vec<&str> {
        let start = format!(r#"{{"ok":{ok}"#);
        answers.lines().filter(|l| l.contains(&start)).collect()
    };
    let (successes, failures) = (lines("true"), lines("false"));
    assert_eq!((successes.len(), failures.len()), (3, 2), "{answers}");
    let once = ReadOnceAt::HideKeyboard.rule(Platform::Ios) == Some(ReadRule::Once);
    let says = |line: &str| line.contains(r#""readOnce":true"#);
    for line in successes {
        assert_eq!(says(line), once, "a success against the table: {line}");
    }
    for line in failures {
        assert!(!says(line), "a failure says it was read once: {line}");
    }
}
