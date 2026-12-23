//! `hide-keyboard` reads the tree until the keyboard has left it.
//!
//! Seen on an iOS simulator, on two screens whose keyboard does close:
//! the runner answered that the keyboard was dismissed, the one tree read
//! straight afterwards still held the keyboard element on its way out, and
//! the command said `verified: false` of a keyboard that was gone a moment
//! later. One read cannot tell "still leaving" from "stayed".

use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{failed_result_of, ok, result_of};
use super::plain_runner::{Answer, runner};

fn tree(children: serde_json::Value) -> Answer {
    Answer::new(
        "200 OK",
        serde_json::json!({
            "rawType": "application", "enabled": true, "selected": false,
            "hasFocus": false, "visible": true,
            "bounds": {"x": 0.0, "y": 0.0, "w": 402.0, "h": 874.0}, "children": children
        })
        .to_string(),
    )
}

fn with_keyboard() -> Answer {
    tree(serde_json::json!([{
        "rawType": "keyboard", "role": "keyboard", "enabled": true, "selected": false,
        "hasFocus": false, "visible": true,
        "bounds": {"x": 0.0, "y": 590.0, "w": 402.0, "h": 226.0}, "children": []
    }]))
}

fn reads(asked: &[String]) -> usize {
    asked.iter().filter(|a| *a == "GET /tree").count()
}

#[test]
fn a_keyboard_still_in_the_first_tree_and_gone_from_the_next_is_verified() {
    let mut platforms = 0;
    for platform in ["ios", "android"] {
        let m = machine("keyboard-leaving");
        let (port, asked) = runner(
            &[
                ("/tree", with_keyboard()),
                ("/tree", tree(serde_json::json!([]))),
            ],
            ok(),
        );
        let said = result_of(&m, &["hide-keyboard", "--platform", platform], port);
        let asked = asked.methods();
        assert_eq!(
            said["verified"], true,
            "{platform}: the keyboard left the tree at the second read and the result \
             does not say so: {said}"
        );
        assert!(said["why"].is_null(), "{platform}: {said}");
        assert_eq!(
            said["after"],
            serde_json::json!({ "keyboard": false }),
            "{platform}: {said}"
        );
        assert_eq!(reads(&asked), 2, "{platform}: {asked:?}");
        let told = asked.iter().position(|a| a == "POST /hide-keyboard");
        let first_read = asked.iter().position(|a| a == "GET /tree");
        assert!(
            told.is_some() && told < first_read,
            "{platform}: the tree was not read after the keyboard was told to go: {asked:?}"
        );
        std::fs::remove_dir_all(&m).unwrap();
        platforms += 1;
    }
    assert_eq!(platforms, 2);
}

/// The sentence's own numbers: how many reads, over how many seconds.
fn reads_and_seconds(why: &str) -> (usize, f64) {
    let rest = why
        .strip_prefix("a keyboard was still in the tree at each of ")
        .unwrap_or_else(|| panic!("the reason does not say how long it was read for: {why}"));
    let (count, rest) = rest
        .split_once(" reads over ")
        .unwrap_or_else(|| panic!("no count of reads: {why}"));
    let seconds = rest
        .strip_suffix(" s after it was told to go")
        .unwrap_or_else(|| panic!("no length of time: {why}"));
    (
        count.parse().expect("a count of reads"),
        seconds.parse().expect("seconds"),
    )
}

#[test]
fn a_keyboard_that_never_leaves_reads_the_same_at_its_last_two_looks() {
    let m = machine("keyboard-staying");
    let (port, asked) = runner(&[("/tree", with_keyboard())], ok());
    let began = std::time::Instant::now();
    let said = failed_result_of(&m, &["hide-keyboard", "--platform", "ios"], port);
    let took = began.elapsed();
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(
        said["after"],
        serde_json::json!({ "keyboard": true }),
        "{said}"
    );
    let why = said["why"].as_str().expect("a reason");
    let (count, seconds) = reads_and_seconds(why);
    assert_eq!(
        count,
        reads(&asked.methods()),
        "the reason counts reads the runner was not asked for: {why}"
    );
    assert!(count >= 2, "one read is not a wait: {why}");
    assert_eq!(said["readOutcome"], "differs", "{said}");
    // 3.0 is inside: the reason prints tenths, so a wait of 2.95 s to 3 s,
    // which is under the 3 s this allows, is printed as 3.0
    assert!(
        (2.0..=3.0).contains(&seconds),
        "the keyboard is given 2 s to leave: {why}"
    );
    // the reason prints tenths, so it may round up by half of one
    assert!(
        took.as_secs_f64() >= seconds - 0.05,
        "the reason names {seconds} s and the whole command took {took:?}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}
