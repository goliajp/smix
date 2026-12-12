//! `smix tap --timeout-ms <n>` is the most the tap looks in all: a target
//! found and then covered at every touch is aimed at again only inside the
//! same bound, so 0 is one aim and one touch, and a bound longer than the
//! driver's usual wait is kept to.

use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{TOUCH, count, failed_tap};
use super::an_act_is_read_back::{BUTTON, android_runner, android_screen, button};
use super::plain_runner::{Answer, Asked};
use serde_json::json;

/// An Android runner whose screen always holds the button, and which
/// answers every touch that something is drawn over it.
fn covered() -> (u16, Asked) {
    let refused = json!({ "error": "target_covered_before_touch", "saw": "id=toast" });
    android_runner(&[
        ("/tree", android_screen(json!([button()]))),
        (
            "/tap-at-norm-coord",
            Answer::new("409 Conflict", refused.to_string()),
        ),
    ])
}

#[test]
fn a_covered_target_with_a_timeout_of_0_is_touched_once_and_the_tap_says_it_looked_once() {
    let (port, asked) = covered();
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("covered-once", &target, &["--timeout-ms", "0"], port);
    assert_eq!(count(&asked.methods(), TOUCH), 1, "{said}");
    assert_eq!(said["code"], "NOT_VISIBLE", "{said}");
    assert_eq!(said["lookedOnce"], true, "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked once)"), "{said}");
    let spent = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(spent < 2000, "one look took {spent} ms: {said}");
}

/// The driver's usual wait is 5 s; a bound of 6 s is kept to, not cut at
/// the usual wait.
#[test]
fn a_covered_target_is_aimed_at_again_for_the_whole_bound_given() {
    let (port, asked) = covered();
    let target = format!("id:{BUTTON}");
    let (said, _) = failed_tap("covered-long", &target, &["--timeout-ms", "6000"], port);
    assert!(count(&asked.methods(), TOUCH) > 1, "{said}");
    assert_eq!(said["code"], "NOT_VISIBLE", "{said}");
    let message = said["message"].as_str().expect("a message");
    assert!(message.ends_with("(looked for up to 6000 ms)"), "{said}");
    let spent = said["lookedMs"].as_u64().expect("lookedMs");
    assert!(
        (6000..9000).contains(&spent),
        "looked for {spent} ms: {said}"
    );
}
