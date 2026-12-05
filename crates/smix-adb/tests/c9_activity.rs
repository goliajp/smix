//! Component names returned by Android's package manager.
use smix_adb::parse_resolved_activity;

#[test]
fn resolve_activity_preserves_the_component_android_will_launch() {
    let package = "dev.smix.fixture.variant";
    for (raw, class) in [
        (
            "dev.smix.fixture.MainActivity",
            Some("dev.smix.fixture.MainActivity"),
        ),
        (
            "dev.smix.fixture.variant.MainActivity",
            Some(".MainActivity"),
        ),
        (".MainActivity", Some(".MainActivity")),
        ("MainActivity", Some(".MainActivity")),
        ("", None),
        (".", None),
    ] {
        let brief = format!("priority=0 preferredOrder=0\n{package}/{raw}\n");
        assert_eq!(
            parse_resolved_activity(&brief, package).as_deref(),
            class,
            "{brief}"
        );
    }
    for brief in ["No activity found", "dev.other/.Main"] {
        assert_eq!(parse_resolved_activity(brief, package), None);
    }
}
