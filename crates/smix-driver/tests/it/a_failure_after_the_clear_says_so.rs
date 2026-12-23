//! An Android fill clears in one request and types in the next. A text no
//! request can carry is refused before the clear, and a typing request that
//! fails after it says the field was emptied, not that nothing was typed.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{Platform, TypedAsk};
use smix_error::FailureCode;
use smix_runner_client::input_text_fits;
use smix_runner_wire::typed::Tapped;
use smix_selector::Selector;
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_binding_fill_empties_first as binding;
use crate::a_fill_says_what_its_clear_did as driving;
use crate::a_fill_whose_field_is_absent_types_nothing::{Runner, asked, count};
use crate::plain_runner::Answer;
use crate::text_tap_fixture::*;

const EMPTIED: &str = "The field was emptied first: it held 7 characters";
const TEXT: &str = "hunter2-marker";
const READS: &str = "reads-marker";

fn android(clear: Value, typed: Answer) -> Runner {
    driving::android(&screen(vec![field(None)]), clear, typed)
}

/// What the driver answers for a fill, or for a set when `set`.
async fn enter(
    r: &Runner,
    set: bool,
    selector: &Selector,
    text: &str,
    ask: &TypedAsk,
    clear: bool,
) -> Result<(), ExpectationFailure> {
    let d = driver(Platform::Android, r);
    let look = Duration::ZERO;
    if set {
        d.set_text(selector, text, ask, None, clear, look).await
    } else {
        d.fill_for(selector, text, ask, None, clear, look).await
    }
    .map(drop)
}

/// The longest text one request carries, named for the field or not.
fn longest(tapped: bool) -> usize {
    let tapped = tapped.then(|| Tapped::of("email", "", None).unwrap());
    let fits = |n: &usize| {
        let bounds = smix_runner_client::ReadBounds::OF_THE_TABLE;
        input_text_fits(&"x".repeat(*n), &bounds, tapped.as_ref()).is_ok()
    };
    let n = (1..3_000)
        .take_while(fits)
        .last()
        .expect("a text that fits");
    assert!(n > 1_000, "{n}");
    n
}

fn too_long(message: &str) {
    assert!(message.contains("/input-text: not sent"), "{message}");
    assert!(!message.contains("emptied"), "{message}");
}

fn no_claim_about_the_text(said: &str) {
    for claim in ["nothing was typed", "nothing was sent"] {
        assert!(!said.to_lowercase().contains(claim), "{claim}: {said}");
    }
}

#[tokio::test]
async fn a_text_no_request_can_carry_leaves_the_field_as_it_was() {
    let ask = TypedAsk::default();
    let set_answer = ok(matched());
    let longest = longest(false);
    for set in [false, true] {
        for selector in [id("email"), focused()] {
            for n in [longest + 1, 3_000] {
                let r = android(cleared(), set_answer.clone());
                let e = enter(&r, set, &selector, &"x".repeat(n), &ask, true).await;
                let e = e.expect_err("too long");
                too_long(&e.message);
                assert_eq!(driving::sent(&r), (0, 0), "{n}");
                assert_eq!(count(&asked(&r), "/tap-at-norm-coord"), 0);
            }
            // one character fewer goes out whole, so the check asked what
            // the request is refused by
            let r = android(cleared(), set_answer.clone());
            enter(&r, set, &selector, &"x".repeat(longest), &ask, true)
                .await
                .expect("it fits");
            assert_eq!(driving::sent(&r), (1, 1));
        }
    }

    // with nothing to clear first the field is tapped and the request refused
    let r = android(cleared(), ok(matched()));
    let e = enter(&r, false, &id("email"), &"x".repeat(3_000), &ask, false).await;
    too_long(&e.expect_err("too long").message);
    assert_eq!(driving::sent(&r), (0, 0));
    assert_eq!(count(&asked(&r), "/tap-at-norm-coord"), 1);
}

#[tokio::test]
async fn a_binding_text_no_request_can_carry_leaves_the_field_as_it_was() {
    let ask = TypedAsk::default();
    let longest = longest(true);
    for n in [longest + 1, 3_000] {
        let (d, asked) = binding::android(cleared(), ok(matched()));
        let e = d.fill("email", &"x".repeat(n), &ask).await;
        let e = e.expect_err("too long");
        too_long(&e.message);
        assert!(e.hint.unwrap().contains("nothing was sent to the device"));
        assert_eq!(asked.methods(), ["GET /health"], "{n}");
    }
    let (d, asked) = binding::android(cleared(), ok(matched()));
    d.fill("email", &"x".repeat(longest), &ask)
        .await
        .expect("it fits");
    assert_eq!(binding::sent(&asked), (1, 1, 0));
}

/// Typing requests that failed with no word on whether the text went in.
fn broken() -> [(Answer, FailureCode); 3] {
    let spent = json!({"ok": false, "error": "text_budget_spent", "saw": "14 of 20 sent"});
    [
        (
            driving::failed(json!({"error": "boom"})),
            FailureCode::DriverError,
        ),
        (
            Answer::new("200 OK", "").hangs_up(),
            FailureCode::DriverError,
        ),
        (ok(spent), FailureCode::DriverError),
    ]
}

/// A clear that found the field empty and sent nothing.
fn already_empty() -> Value {
    json!({"ok": true, "status": "ok", "method": "already-empty", "deletes": 0, "clears": 0,
        "held": 0, "beforeLength": 0, "focusJudged": "in"})
}

#[tokio::test]
async fn a_typing_request_that_failed_says_what_the_clear_did() {
    let ask = TypedAsk::default();
    for (answer, code) in broken() {
        for selector in [id("email"), focused()] {
            let r = android(cleared(), answer.clone());
            let e = enter(&r, false, &selector, "abcdef", &ask, true).await;
            let e = e.expect_err("broke");
            assert!(e.message.ends_with(EMPTIED), "{}", e.message);
            assert_eq!(e.code, code, "{}", e.message);
            no_claim_about_the_text(&format!("{} {:?}", e.message, e.hint));
            assert!(e.typed.is_none());
            assert_eq!(driving::sent(&r), (1, 1));

            let r = android(already_empty(), answer.clone());
            let e = enter(&r, false, &selector, "abcdef", &ask, true).await;
            let e = e.expect_err("broke");
            assert!(!e.message.contains("The field was"), "{}", e.message);
        }

        let (d, asked) = binding::android(cleared(), answer.clone());
        let e = binding::refusal(&d).await;
        assert!(e.message.contains(EMPTIED), "{}", e.message);
        assert_eq!(e.code, code, "{}", e.message);
        no_claim_about_the_text(&format!("{} {:?}", e.message, e.hint));
        assert_eq!(binding::sent(&asked), (1, 1, 0));

        let (d, _) = binding::android(already_empty(), answer);
        let e = binding::refusal(&d).await;
        assert!(!e.message.contains("The field was"), "{}", e.message);
    }
}

#[tokio::test]
async fn typing_that_stopped_says_what_the_clear_did_and_one_that_differs_says_what_is_held() {
    let ask = TypedAsk::default();
    let stopped = json!({"ok": false, "error": "focus_left", "readOutcome": "unread",
        "unreadBecause": "focus_left", "focusJudged": "in"});
    let differs = json!({"ok": false, "error": "text_did_not_land", "readOutcome": "differs",
        "heldText": "abc", "heldLength": 3, "typedLength": 6, "focusJudged": "in"});
    for (answer, says) in [(stopped, true), (differs, false)] {
        let r = android(cleared(), ok(answer.clone()));
        let e = enter(&r, false, &id("email"), "abcdef", &ask, true).await;
        let e = e.expect_err("not as asked");
        assert_eq!(e.message.ends_with(EMPTIED), says, "{}", e.message);
        assert_eq!(e.typed.unwrap().before().unwrap().chars, 7);

        let (d, _) = binding::android(cleared(), ok(answer));
        let e = binding::refusal(&d).await;
        assert_eq!(e.message.ends_with(EMPTIED), says, "{}", e.message);
    }
}

#[tokio::test]
async fn a_failure_after_the_clear_of_a_secret_gives_a_length_and_no_text() {
    let quoting = format!("{} and {READS} were in {OTHER_VALUE}", TEXT.to_uppercase());
    let ask = TypedAsk {
        reads: Some(READS.into()),
        secret: true,
        ..TypedAsk::default()
    };
    let mut elsewhere = refused(true);
    elsewhere["saw"] = quoting.as_str().into();
    let quotes = |word: &str| json!({"error": word, "message": quoting, "saw": quoting});
    let answers = [
        driving::failed(quotes("boom")),
        // this refusal names the windows on the screen and quotes no field
        driving::failed(json!({"error": "no_focused_field", "message": format!("{TEXT} {READS}")})),
        Answer::new("200 OK", "").hangs_up(),
        ok(elsewhere),
    ];
    for answer in answers {
        let r = android(cleared(), answer.clone());
        let e = enter(&r, false, &id("email"), TEXT, &ask, true).await;
        let (d, _) = binding::android(cleared(), answer);
        let bound = d.fill("email", TEXT, &ask).await.expect_err("broke");
        let driven = e.expect_err("broke");
        for message in [&driven.message, &bound.message] {
            assert!(message.contains(EMPTIED), "{message}");
        }
        for said in [
            format!("{} {:?}", driven.message, driven.hint),
            format!("{bound:?}"),
        ] {
            let said = said.to_lowercase();
            for hidden in [TEXT, READS, "stored-value-marker", OTHER_VALUE] {
                assert!(!said.contains(hidden), "{said}");
            }
        }
    }
}
