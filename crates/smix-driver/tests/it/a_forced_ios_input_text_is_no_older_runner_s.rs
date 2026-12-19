//! Typing at a named field in key-events mode: iOS sends the keys whatever
//! its look said, so its answer is not called an older runner's.

use serde_json::{Value, json};
use smix_driver::{TypedAsk, TypedRead};

use crate::a_binding_fill_empties_first::on;
use crate::a_fill_whose_field_is_absent_types_nothing::count;
use crate::a_route_the_runner_lacks_is_explained::{android_health, apple_health};
use crate::plain_runner::Answer;
use crate::text_tap_fixture::{matched, ok};

const OURS: &str = env!("CARGO_PKG_VERSION");
const BRING_UP: &str = "the runner on this port is older than this smix: replace it with \
     `smix runner down --device <device>`, then `smix runner up --device <device> --app <bundle-id>` \
     (with `--platform android` for an Android device that is not registered)";
const WORDS: [&str; 3] = ["elsewhere", "tappedNotSeen", "noFocusSeen"];

/// What iOS answers `/input-text` with when its one look said `word`: no
/// delete key is sent there, so it counts no clear.
fn unjudged(word: &str) -> Value {
    let mut body = json!({"ok": true, "readOutcome": "unread",
        "unreadBecause": "focus_not_judged", "saw": "the look said it",
        "focusJudged": word, "typedLength": 6});
    if word != "noFocusSeen" {
        body["focused"] = json!({"identifier": "other", "type": "textField",
            "frame": [0.0, 0.0, 10.0, 10.0]});
    }
    body
}

/// What a runner older than the refusals answers: it typed whatever its
/// look said, and read the field.
fn typed_anyway(word: &str) -> Value {
    let mut body = matched();
    body["focusJudged"] = word.into();
    body
}

/// Typed once, and the runner is never asked what it is.
async fn typed(health: Answer, body: Value, key_events: bool) -> TypedRead {
    let (d, asked) = on(health, &[("/input-text", ok(body))]);
    let ask = TypedAsk {
        key_events,
        ..TypedAsk::default()
    };
    let read = d.input_text("abcdef", &ask, Some("email")).await;
    let log = asked.lock().expect("log");
    assert_eq!((count(&log, "/input-text"), count(&log, "/health")), (1, 0));
    read.expect("an unread is no failure")
}

fn says_it_went_unjudged(read: &TypedRead, word: &str) {
    assert_eq!(read.unread_because(), Some("focus_not_judged"), "{word}");
    let clause = match word {
        "elsewhere" => "; it was in textField \"other\"",
        _ => "",
    };
    let why = format!(
        "typed in key-events mode: the keyboard focus was not seen in {{ id=\"email\" }}\
         {clause}; no clear was requested and the resulting text was not read"
    );
    let warning = read.warning().expect("a warning");
    assert!(warning.ends_with(&why), "{word}: {warning}");
    assert!(!warning.contains(BRING_UP), "{word}: {warning}");
    assert!(!warning.contains("--force-key-events"), "{word}: {warning}");
}

#[tokio::test]
async fn a_forced_ios_typing_says_its_keys_went_unjudged_and_that_nothing_was_read() {
    for word in WORDS {
        let read = typed(apple_health(OURS), unjudged(word), true).await;
        says_it_went_unjudged(&read, word);
    }
}

/// The text is typed and told the same where `/health` does not answer.
#[tokio::test]
async fn a_forced_ios_typing_does_not_need_health() {
    let down = Answer::new("503 Service Unavailable", "");
    let read = typed(down, unjudged("elsewhere"), true).await;
    says_it_went_unjudged(&read, "elsewhere");
}

/// Only iOS in key-events mode goes on where a runner of this smix refuses,
/// and it says so; any other answer with such a word is an older runner's.
#[tokio::test]
async fn any_other_typing_that_went_on_is_an_older_runner_s() {
    let android = || android_health(OURS);
    let ios = || apple_health(OURS);
    for word in ["tappedNotSeen", "noFocusSeen"] {
        let rows = [
            ("android, key events", android(), typed_anyway(word), true),
            ("android", android(), typed_anyway(word), false),
            ("ios read it, key events", ios(), typed_anyway(word), true),
            ("ios", ios(), unjudged(word), false),
        ];
        for (row, health, body, key_events) in rows {
            let read = typed(health, body, key_events).await;
            assert_eq!(read.unread_because(), Some("focus_not_judged"), "{row}");
            let why = read.why().expect("a reason");
            assert!(why.ends_with(BRING_UP), "{row} {word}: {why}");
            assert!(!why.contains("key-events"), "{row} {word}: {why}");
        }
    }
}
