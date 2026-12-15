use super::{differs, focused, said, text, value};
use smix_runner_wire::typed::READ_TEXT_SHOWN;

#[test]
fn a_text_environment_variable_hides_a_plain_fields_reading() {
    let body = differs(7, "HUNTER2", false);
    let env = [("SMIX_IT_FILL_TEXT", "hunter2")];
    let (out, _) = focused(
        "ios",
        body.clone(),
        &["--text-env", "SMIX_IT_FILL_TEXT"],
        &env,
    );
    let result = said(&out, 1);
    assert_eq!(result["read"], value!({ "chars": 7 }), "{result}");
    assert_eq!(result["after"]["chars"], 7, "{result}");
    for spelling in ["HUNTER2", "hunter2"] {
        assert_eq!(text(&out).matches(spelling).count(), 0, "{}", text(&out));
    }
    let (out, _) = focused("ios", body, &["--text", "hunter2"], &[]);
    let result = said(&out, 1);
    assert_eq!(result["read"], "HUNTER2", "{result}");
    assert!(text(&out).matches("HUNTER2").count() >= 1);
}

#[test]
fn a_long_plain_read_is_cut_at_a_whole_joined_emoji() {
    let family = "👨‍👩‍👧";
    let family_size = family.chars().count();
    let long = format!("a{}", family.repeat(READ_TEXT_SHOWN));
    let (out, _) = focused("ios", differs(1, &long, false), &["--text", "x"], &[]);
    let result = said(&out, 1);
    let read = result["read"].as_str().expect("plain reading");
    let suffix = format!(
        "… (truncated, {} characters in total)",
        1 + family_size * READ_TEXT_SHOWN
    );
    let prefix = read
        .strip_suffix(&suffix)
        .expect("the truncation mark and total");
    let whole_families = READ_TEXT_SHOWN / family_size;
    assert_eq!(prefix, format!("a{}", family.repeat(whole_families - 1)));
    assert!(!prefix.ends_with('\u{200D}'), "{prefix}");
    assert_eq!(result["after"]["truncated"], true, "{result}");
    let exact = family.repeat(whole_families);
    let (out, _) = focused("ios", differs(1, &exact, false), &["--text", "x"], &[]);
    let result = said(&out, 1);
    assert_eq!(result["read"], exact, "{result}");
    assert!(result["after"].get("truncated").is_none(), "{result}");
}
