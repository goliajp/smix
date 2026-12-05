use super::*;

#[test]
fn an_activity_named_in_full_keeps_its_name() {
    let brief = "priority=0 preferredOrder=0\ncom.qualcomm.insight/com.qualcomm.insight.feature.MainActivity\n";
    assert_eq!(
        activity_from_brief(brief, "com.qualcomm.insight").as_deref(),
        Some("com.qualcomm.insight.feature.MainActivity")
    );
    assert_eq!(
        activity_from_brief("dev.smix.fixture/.MainActivity", "dev.smix.fixture").as_deref(),
        Some(".MainActivity")
    );
    assert_eq!(activity_from_brief("No activity found", "a.b"), None);
}

#[test]
fn a_link_is_one_word_for_the_device_shell() {
    assert_eq!(shell_quoted("x://h?a=1&b=2"), "'x://h?a=1&b=2'");
    assert_eq!(shell_quoted("it's"), "'it'\\''s'");
}
