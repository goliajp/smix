//! A binding's reading in key-events mode names no command line option,
//! which no binding has, and what it says of the element that held the
//! focus keeps a declared secret out.

use serde_json::{Value, json};
use smix_driver::binding::BindingDriver;
use smix_driver::{FocusJudged, ReadOutcome, TypedAsk, TypedRead};

use crate::a_binding_fill_empties_first::on;
use crate::a_route_the_runner_lacks_is_explained::apple_health;
use crate::text_tap_fixture::{ok, refused};

const SECRET: &str = "hunter2-marker";
const OLD_TEXT: &str = "old text may remain in the field";

fn forced(identifier: &str) -> Value {
    json!({"ok": true, "readOutcome": "unread", "unreadBecause": "focus_not_judged",
        "focusJudged": "elsewhere", "typedLength": 14,
        "focused": {"identifier": identifier, "type": "textField", "frame": [0, 0, 1, 1]}})
}

fn ios(route: &str, answer: Value) -> BindingDriver {
    on(
        apple_health(env!("CARGO_PKG_VERSION")),
        &[(route, ok(answer))],
    )
    .0
}

fn keys(secret: bool) -> TypedAsk {
    TypedAsk {
        key_events: true,
        secret,
        ..TypedAsk::default()
    }
}

fn unread(read: &TypedRead) -> (String, String) {
    assert_eq!(read.read_outcome(), ReadOutcome::Unread);
    assert_eq!(read.focus_judged(), Some(FocusJudged::Elsewhere));
    let why = read.why().expect("why").to_string();
    (why, read.warning().expect("a warning").to_string())
}

#[tokio::test]
async fn a_forced_fill_says_the_mode_and_never_the_option() {
    let d = ios("/fill", forced("other"));
    let read = d.fill("email", "abc", &keys(false)).await.expect("typed");
    let (why, warning) = unread(&read);
    let said = format!(
        "typed in key-events mode: the keyboard focus was not seen in {{ id=\"email\" }}; \
         it was in textField \"other\"; {OLD_TEXT}"
    );
    assert!(why.ends_with(&said), "{why}");
    assert!(warning.ends_with(&said), "{warning}");
    assert!(!warning.contains("--force-key-events"), "{warning}");
}

#[tokio::test]
async fn a_forced_reading_keeps_a_secret_out_and_says_what_held_the_focus() {
    let mut walked = 0;
    for (route, named) in [("/fill", true), ("/input-text", false)] {
        for said in [SECRET, "HUNTER2-marker", "nter2-mark"] {
            let d = ios(route, forced(said));
            let read = if named {
                d.fill("email", SECRET, &keys(true)).await
            } else {
                d.input_text(SECRET, &keys(true), Some("email")).await
            };
            let read = read.expect("typed");
            let (why, _) = unread(&read);
            assert!(
                why.contains("it was in textField \"***\""),
                "{route}: {why}"
            );
            let shown = format!("{read:?}").to_lowercase();
            assert!(!shown.contains(&said.to_lowercase()), "{route}: {shown}");
            walked += 1;
        }
    }
    assert_eq!(walked, 6);
}

#[tokio::test]
async fn a_typed_secret_refused_for_the_focus_is_not_quoted() {
    let mut refusal = refused(true);
    refusal["focused"]["identifier"] = SECRET.into();
    let d = ios("/input-text", refusal);
    for (secret, quoted) in [(true, false), (false, true)] {
        let ask = TypedAsk {
            secret,
            ..TypedAsk::default()
        };
        let e = d.input_text(SECRET, &ask, Some("email")).await;
        let e = e.expect_err("refused");
        assert!(e.message.contains("other-type"), "{}", e.message);
        let shown = format!("{e:?}");
        assert_eq!(shown.contains(SECRET), quoted, "{shown}");
    }
}
