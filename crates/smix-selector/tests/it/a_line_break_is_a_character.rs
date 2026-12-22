//! A label that runs over several lines is matched as it is written: a
//! line break is one character of the text, never folded into a space and
//! never trimmed away. A literal names every character; a regular
//! expression is a search, its `.` stops at a line break and its `^` and
//! `$` are the ends of the whole text unless the pattern says otherwise.

use smix_screen::{A11yNode, Rect};
use smix_selector::{Pattern, match_text};

const THREE_LINES: &str = "Clockwise: In (+1)\nCounter-clockwise: Out (-1)\nTrigger point: Feet";

fn labelled(label: &str) -> A11yNode {
    A11yNode {
        visible_bounds: None,
        touch_bounds: None,
        drawing_order: None,
        takes_touches: None,
        hittable: None,
        window: None,
        unreadable_windows: None,
        unreadable_application_windows: None,
        window_frame: None,
        raw_type: "staticText".into(),
        element_type_raw: 48,
        role: None,
        identifier: None,
        label: Some(label.into()),
        title: None,
        placeholder_value: None,
        value: None,
        text: None,
        bounds: Rect {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        enabled: true,
        selected: false,
        checked: None,
        has_focus: false,
        visible: true,
        children: vec![],
    }
}

fn literal(label: &str, written: &str) -> bool {
    match_text(&labelled(label), &Pattern::text(written))
}

fn regex(label: &str, written: &str) -> bool {
    match_text(&labelled(label), &Pattern::regex(written))
}

#[test]
fn a_literal_with_the_line_breaks_matches_the_whole_label() {
    assert!(literal(THREE_LINES, THREE_LINES));
    assert!(literal(THREE_LINES, &THREE_LINES.to_uppercase()));
}

#[test]
fn a_literal_matches_no_other_spelling_of_the_break() {
    let with_spaces = THREE_LINES.replace('\n', " ");
    let with_the_two_characters = THREE_LINES.replace('\n', "\\n");
    let first_line = THREE_LINES.lines().next().expect("a first line");
    assert_eq!(first_line, "Clockwise: In (+1)");
    assert!(!literal(THREE_LINES, &with_spaces));
    assert!(!literal(THREE_LINES, &with_the_two_characters));
    assert!(!literal(THREE_LINES, first_line));
}

#[test]
fn a_regex_is_a_search_and_its_dot_stops_at_a_line_break() {
    assert!(regex(THREE_LINES, "Clockwise.*"));
    assert!(regex(THREE_LINES, "Trigger point"));
    assert!(!regex(THREE_LINES, "Clockwise.*Feet"));
}

#[test]
fn a_regex_crosses_lines_when_it_says_so() {
    assert!(regex(THREE_LINES, "(?s)Clockwise.*Feet"));
    assert!(regex(THREE_LINES, r"Clockwise[\s\S]*Feet"));
    assert!(regex(THREE_LINES, r"\(\+1\)\nCounter"));
    assert!(regex(THREE_LINES, "(?s)^Clockwise.*Feet$"));
}

#[test]
fn a_regex_anchor_is_an_end_of_the_text_until_it_is_told_lines() {
    assert!(regex(THREE_LINES, "^Clockwise"));
    assert!(regex(THREE_LINES, "Feet$"));
    assert!(!regex(THREE_LINES, "^Counter"));
    assert!(!regex(THREE_LINES, r"\(\+1\)$"));
    assert!(regex(THREE_LINES, "(?m)^Counter"));
    assert!(regex(THREE_LINES, r"(?m)\(\+1\)$"));
}

#[test]
fn a_carriage_return_is_kept_beside_the_line_feed() {
    let label = "Line one\r\nLine two";
    assert!(literal(label, label));
    assert!(!literal(label, "Line one\nLine two"));
    assert!(regex(label, r"Line one\s+Line two"));
    assert!(regex(label, r"one\r\nLine"));
}

#[test]
fn a_break_at_either_end_is_not_trimmed() {
    let label = "\nTitle\n";
    assert!(literal(label, label));
    assert!(!literal(label, "Title"));
    assert!(regex(label, "Title"));
    assert!(!regex(label, "^Title$"));
    assert!(regex(label, "(?m)^Title$"));
}

#[test]
fn a_no_break_space_is_not_a_space_to_a_literal() {
    let label = "Trigger\u{a0}point";
    assert!(literal(label, label));
    assert!(!literal(label, "Trigger point"));
    assert!(regex(label, r"Trigger\spoint"));
}
