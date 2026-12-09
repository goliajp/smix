//! Which ways of writing a selector's text in a flow carry a line break.
//!
//! A label over several lines is matched character for character, so the
//! flow has to hold a real line break where the label has one. YAML reads
//! `\n` as a break only between double quotes; a block scalar keeps the
//! breaks typed into it, and keeps one more at its end unless it is
//! written `|-`. Every other style gives the selector something else.

use smix_adapter_maestro::{Step, parse_flow_yaml};
use smix_selector::{Pattern, Selector};

const TWO_LINES: &str = "Clockwise: In (+1)\nTrigger point: Feet";

fn selector_of(step: &str) -> Selector {
    let yaml = format!("appId: com.example\n---\n{step}\n");
    let flow = parse_flow_yaml(&yaml).unwrap_or_else(|e| panic!("{yaml}: {e:?}"));
    match flow.steps.first().expect("one step") {
        Step::TapOn(smix_adapter_maestro::TapOnArgs { selector, .. })
        | Step::AssertVisible(smix_adapter_maestro::AssertVisibleArgs { selector, .. })
        | Step::AssertNotVisible(smix_adapter_maestro::AssertNotVisibleArgs { selector, .. }) => {
            selector.clone()
        }
        other => panic!("unexpected step: {other:?}"),
    }
}

fn text_of(step: &str) -> String {
    match selector_of(step) {
        Selector::Text {
            text: Pattern::Text(s),
            ..
        } => s,
        Selector::Label { label, .. } => label,
        other => panic!("not a literal text or label: {other:?}"),
    }
}

#[test]
fn double_quotes_and_a_stripped_block_carry_the_break() {
    let carried = [
        r#"- assertVisible: "Clockwise: In (+1)\nTrigger point: Feet""#,
        r#"- assertVisible: { text: "Clockwise: In (+1)\nTrigger point: Feet" }"#,
        r#"- assertVisible: { label: "Clockwise: In (+1)\nTrigger point: Feet" }"#,
        r#"- assertNotVisible: { text: "Clockwise: In (+1)\nTrigger point: Feet" }"#,
        r#"- tapOn: { text: "Clockwise: In (+1)\nTrigger point: Feet" }"#,
        "- assertVisible:\n    text: |-\n      Clockwise: In (+1)\n      Trigger point: Feet",
        "- assertNotVisible:\n    label: |-\n      Clockwise: In (+1)\n      Trigger point: Feet",
    ];
    assert_eq!(carried.len(), 7);
    for step in carried {
        assert_eq!(text_of(step), TWO_LINES, "{step}");
    }
}

#[test]
fn the_other_styles_write_something_else() {
    let backslash_n = "Clockwise: In (+1)\\nTrigger point: Feet";
    let folded = "Clockwise: In (+1) Trigger point: Feet";
    let cases: [(&str, &str); 5] = [
        (
            r#"- assertVisible: { text: 'Clockwise: In (+1)\nTrigger point: Feet' }"#,
            backslash_n,
        ),
        (
            "- assertVisible:\n    text: Clockwise In (+1)\\nTrigger point Feet",
            "Clockwise In (+1)\\nTrigger point Feet",
        ),
        (
            "- assertVisible:\n    text: >-\n      Clockwise: In (+1)\n      Trigger point: Feet",
            folded,
        ),
        (
            "- assertVisible:\n    text: \"Clockwise: In (+1)\n      Trigger point: Feet\"",
            folded,
        ),
        (
            "- assertVisible:\n    text: |\n      Clockwise: In (+1)\n      Trigger point: Feet",
            "Clockwise: In (+1)\nTrigger point: Feet\n",
        ),
    ];
    for (step, read) in cases {
        let got = text_of(step);
        assert_eq!(got, read, "{step}");
        assert_ne!(got, TWO_LINES, "{step}");
    }
}

#[test]
fn a_regex_written_in_a_flow_reaches_the_pattern_as_typed() {
    let cases: [(&str, &str); 3] = [
        (
            r#"- assertVisible: { text: { regex: "(?s)Clockwise.*Feet" } }"#,
            "(?s)Clockwise.*Feet",
        ),
        (
            r#"- assertVisible: { text: { regex: "Clockwise[\\s\\S]*Feet" } }"#,
            r"Clockwise[\s\S]*Feet",
        ),
        (
            r#"- assertVisible: { text: { regex: 'Clockwise[\s\S]*Feet' } }"#,
            r"Clockwise[\s\S]*Feet",
        ),
    ];
    for (step, read) in cases {
        match selector_of(step) {
            Selector::Text {
                text: Pattern::Regex { regex, .. },
                ..
            } => assert_eq!(regex, read, "{step}"),
            other => panic!("{step}: not a regex: {other:?}"),
        }
    }
}

#[test]
fn a_bare_string_with_a_dot_and_a_star_is_a_literal() {
    match selector_of(r#"- assertVisible: { text: "Clockwise.*" }"#) {
        Selector::Text {
            text: Pattern::Text(s),
            ..
        } => assert_eq!(s, "Clockwise.*"),
        other => panic!("read as a pattern: {other:?}"),
    }
}
