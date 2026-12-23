use super::{
    source_tree,
    tool_bodies::{code_only, tools},
};
use std::path::Path;

#[test]
fn every_selector_handler_uses_its_own_row_and_bounded_action() {
    let tools = tools();
    assert_eq!(tools.len(), 25);
    for (name, row, method) in [
        ("tap", "TAP", "bound"),
        ("tap_then_screenshot", "TAP_THEN_SCREENSHOT", "bound"),
        ("assert_visible", "ASSERT_VISIBLE", "bound"),
        ("assert_not_visible", "ASSERT_NOT_VISIBLE", "bound"),
        ("scroll", "SCROLL", "bound"),
        ("long_press", "LONG_PRESS", "bound"),
        ("double_tap", "DOUBLE_TAP", "bound"),
        ("drag", "DRAG", "bound_of_two"),
        ("fill", "FILL", "bound"),
        ("find", "FIND", "refused"),
    ] {
        let body: String = tools[&format!("smix_{name}")].split_whitespace().collect();
        let use_row = format!("timeout::{row}.{method}(");
        assert_eq!(body.matches(&use_row).count(), 1, "{name}");
        assert_eq!(body.matches("timeout::").count(), 1, "{name}");
        assert!(
            body.find(&use_row).unwrap() < body.find("bound_app(").unwrap(),
            "{name}"
        );
        if name != "find" {
            let called = format!("bounded::{name}(");
            assert_eq!(body.matches(&called).count(), 1, "{name}");
            assert_eq!(
                body.matches("McpError::internal_error(").count(),
                0,
                "{name}"
            );
            assert_eq!(
                body.matches("bounded::Failed::into_error").count(),
                1,
                "{name}"
            );
        }
    }
}

#[test]
fn handlers_do_not_call_bounded_sdk_methods_directly() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = source_tree::files(&dir, "rs");
    let mut handlers = 0;
    for (_, text) in &files {
        let code = code_only(text);
        if !code.contains("#[tool_router") {
            continue;
        }
        handlers += 1;
        let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        for method in [
            "tap",
            "tap_at_coord",
            "tap_then_capture",
            "tap_by_text_ocr",
            "long_press",
            "long_press_at_coord",
            "double_tap",
            "double_tap_at_coord",
            "fill",
            "drag_between",
            "assert_visible",
            "assert_not_visible",
            "locate",
            "scroll",
        ] {
            assert_eq!(
                compact.matches(&format!("app.{method}(")).count(),
                0,
                "{method}"
            );
        }
    }
    assert_eq!(handlers, 7);
}
