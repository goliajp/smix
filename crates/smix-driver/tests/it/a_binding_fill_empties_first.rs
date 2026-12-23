//! A fill through a language binding empties the field first, on both
//! platforms, and types nothing where the clear or the focus says not to.

use serde_json::{Value, json};
use smix_driver::binding::{BindingDriver, BindingFailure};
use smix_driver::{FocusJudged, ReadOutcome, TypedAsk, TypedRead};
use smix_error::{Cause, FailureCode};

use crate::a_fill_whose_field_is_absent_types_nothing::count;
use crate::a_route_the_runner_lacks_is_explained::{android_health, apple_health};
use crate::plain_runner::{Answer, Asked, runner};
use crate::text_tap_fixture::{OTHER_VALUE, cleared, field, focused, matched, ok, refused, screen};

const SAW: &str = "the windows on screen, top first: the app's own";
const OURS: &str = env!("CARGO_PKG_VERSION");

/// The binding on a stand-in runner whose `/health` is `health`.
pub(crate) fn on(health: Answer, routes: &[(&str, Answer)]) -> (BindingDriver, Asked) {
    let mut stored = field(Some("stored-value-marker"));
    // with no label, a listed field is shown by its value
    stored.label = None;
    let view = screen(vec![stored]);
    let mut paths = vec![("/health", health), ("/tree", ok(json!(view)))];
    paths.extend_from_slice(routes);
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    (BindingDriver::new(port), asked)
}

fn ios(filled: Answer) -> (BindingDriver, Asked) {
    on(apple_health(OURS), &[("/fill", filled)])
}

pub(crate) fn android(clear: Value, typed: Answer) -> (BindingDriver, Asked) {
    let routes = [("/clear-text", ok(clear)), ("/input-text", typed)];
    on(android_health(OURS), &routes)
}

async fn fill(d: &BindingDriver, text: &str) -> Result<TypedRead, BindingFailure> {
    d.fill("email", text, &TypedAsk::default()).await
}

pub(crate) async fn refusal(d: &BindingDriver) -> BindingFailure {
    fill(d, "abcdef").await.expect_err("nothing is typed")
}

/// `/clear-text` and `/input-text` requests, and `/fill` ones.
pub(crate) fn sent(asked: &Asked) -> (usize, usize, usize) {
    let log = asked.lock().expect("log");
    let n = |path| count(&log, path);
    (n("/clear-text"), n("/input-text"), n("/fill"))
}

/// Android types nothing while no field holds the focus, whoever asks.
fn advises_on_android(e: &BindingFailure) {
    let hint = e.hint.as_deref().expect("a focus refusal says what to do");
    assert_eq!(
        hint,
        "check that nothing covers the field and that it is editable"
    );
}

fn advises_a_binding(e: &BindingFailure) {
    let hint = e.hint.as_deref().expect("a focus refusal says what to do");
    assert!(hint.contains("tap it and call inputText"), "{hint}");
    assert!(hint.ends_with("what the field holds."), "{hint}");
    assert!(!hint.contains("--force-key-events"), "{hint}");
    assert!(!hint.contains("with_force_key_events"), "{hint}");
}

#[tokio::test]
async fn on_ios_one_request_clears_and_types_where_the_tap_went() {
    // an empty field gives no count there, so no `beforeLength`
    let mut empty = matched();
    empty.as_object_mut().unwrap().remove("beforeLength");
    let (d, asked) = ios(ok(empty));
    let read = fill(&d, "abcdef").await.expect("filled");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(read.before(), None);
    assert_eq!(read.focus_judged(), Some(FocusJudged::In));
    assert_eq!(asked.methods(), ["GET /health", "POST /fill"]);
    let body = asked.lock().unwrap()[1].1.clone();
    assert_eq!(body["clearFirst"], true);
    assert_eq!(body["selector"]["focused"], true, "{body}");
    assert_eq!(body["tapped"], json!({"identifier": "email"}));
    assert_eq!(body["text"], "abcdef");

    // no text empties the field, and the platform is not asked again
    fill(&d, "").await.expect("emptied");
    let after = ["GET /health", "POST /fill", "POST /fill"];
    assert_eq!(asked.methods(), after);
    assert_eq!(asked.lock().unwrap()[2].1["text"], "");
    assert_eq!(asked.lock().unwrap()[2].1["clearFirst"], true);
}

#[tokio::test]
async fn an_ios_focus_refusal_names_the_field_and_what_a_binding_can_do() {
    let not_seen = json!({"ok": false, "error": "focus_not_seen", "waitedMs": 6000, "saw": SAW});
    for body in [refused(true), refused(false), not_seen] {
        let (d, asked) = ios(ok(body.clone()));
        let e = refusal(&d).await;
        assert_eq!(e.code, FailureCode::ElementNotFound, "{body}");
        assert!(e.message.contains("id=\"email\""), "{}", e.message);
        advises_a_binding(&e);
        assert_eq!(sent(&asked), (0, 0, 1));
    }

    let nothing = "the runner found no element holding focus and no keyboard";
    for (saw, said) in [(Some(SAW), SAW), (None, nothing)] {
        let mut body =
            json!({"ok": false, "error": "not_found", "selector": {"text": "_focused_"}});
        if let Some(saw) = saw {
            body["saw"] = saw.into();
        }
        let (d, asked) = ios(Answer::new("404 Not Found", body.to_string()));
        let e = refusal(&d).await;
        assert_eq!(e.code, FailureCode::ElementNotFound);
        let sentence = format!(
            "{{ id=\"email\" }} was tapped and did not take keyboard focus, so nothing was typed: {said}"
        );
        assert!(e.message.contains(&sentence), "{}", e.message);
        let unwritten = smix_selector::describe_selector(&focused());
        for word in ["_focused_", unwritten.as_str()] {
            assert!(!e.message.contains(word), "{}", e.message);
        }
        advises_a_binding(&e);
        assert_eq!(sent(&asked), (0, 0, 1));
    }

    // a name that other fields have too is refused again however the field is
    // uncovered, so the advice is the one that ends it
    let mut shared = refused(true);
    shared["sharedName"] = true.into();
    let on_ios = ios(ok(shared.clone()));
    let on_android = android(shared, ok(matched()));
    for ((d, asked), requests) in [(on_ios, (0, 0, 1)), (on_android, (1, 0, 0))] {
        let e = refusal(&d).await;
        assert_eq!(e.code, FailureCode::ElementNotFound);
        let hint = e.hint.as_deref();
        assert_eq!(hint, Some("give each field its own identifier"));
        assert_eq!(sent(&asked), requests);
    }

    // text typed where the focus is keeps the advice it had
    let (d, _) = on(apple_health(OURS), &[("/input-text", ok(refused(false)))]);
    let e = d
        .input_text("abcdef", &TypedAsk::default(), Some("email"))
        .await
        .expect_err("the focus is elsewhere");
    assert!(e.hint.unwrap().contains("name the field itself"));

    // and is refused, not read, where no element held the focus
    let none = json!({"ok": false, "error": "focus_not_seen", "waitedMs": 6000,
        "saw": "no element held the keyboard focus for 6 s"});
    let (d, _) = on(apple_health(OURS), &[("/input-text", ok(none))]);
    let e = d
        .input_text("abcdef", &TypedAsk::default(), Some("email"))
        .await
        .expect_err("no element held the focus");
    assert_eq!(e.code, FailureCode::ElementNotFound);
    assert!(
        e.message
            .contains("was tapped and did not take keyboard focus, so nothing was typed"),
        "{}",
        e.message
    );
    assert!(!e.hint.unwrap().contains("--force-key-events"));
}

#[tokio::test]
async fn on_android_the_clear_and_the_typing_name_the_same_field() {
    let (d, asked) = android(cleared(), ok(matched()));
    let read = fill(&d, "abcdef").await.expect("filled");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(read.before().unwrap().chars, 7);
    let order = ["GET /health", "POST /clear-text", "POST /input-text"];
    assert_eq!(asked.methods(), order);
    for (_, body) in &asked.lock().unwrap()[1..] {
        assert_eq!(body["tapped"], json!({"identifier": "email"}));
        assert_eq!(body.get("focusRect"), None);
        // the caller made the tap, so there is no note to send back
        assert_eq!(body.get("fieldNote"), None);
    }

    fill(&d, "ghi").await.expect("filled again");
    assert_eq!(count(&asked.lock().unwrap(), "/health"), 1);
    assert_eq!(sent(&asked), (2, 2, 0));
}

fn not_read() -> Value {
    json!({"ok": true, "status": "ok", "unreadBecause": "no_value", "focusJudged": "in"})
}

#[tokio::test]
async fn an_android_clear_that_could_not_be_read_does_not_stop_the_typing() {
    let (d, asked) = android(not_read(), ok(matched()));
    let read = fill(&d, "abcdef").await.expect("typed");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(sent(&asked), (1, 1, 0));

    // one nobody judged the focus of leaves the fill unread
    let mut unjudged = cleared();
    unjudged.as_object_mut().unwrap().remove("focusJudged");
    let (d, asked) = android(unjudged, ok(matched()));
    let read = fill(&d, "abcdef").await.expect("typed");
    assert_eq!(read.read_outcome(), ReadOutcome::Unread);
    assert_eq!(read.unread_because(), Some("focus_not_judged"));
    assert_eq!(sent(&asked), (1, 1, 0));
}

#[tokio::test]
async fn an_android_clear_that_stopped_types_nothing() {
    let lost = |word| {
        json!({"ok": false, "status": word, "method": "key-events", "deletes": 16, "clears": 2,
            "beforeLength": 9, "focusJudged": "in", "saw": SAW})
    };
    let full = json!({"ok": false, "status": "field_not_empty", "error": "field_not_empty",
        "held": 3, "heldLength": 3, "remainsLength": 3, "clears": 2, "focusJudged": "in"});
    let nobody = json!({"ok": false, "status": "no_focused_field", "deletes": 0, "clears": 0,
        "held": -1, "saw": SAW});
    for (clear, code, says) in [
        (
            full,
            FailureCode::AssertionFailed,
            "still held 3 characters",
        ),
        (
            lost("focus_left"),
            FailureCode::AssertionFailed,
            "before the focus left it; nothing was typed",
        ),
        (
            lost("field_left"),
            FailureCode::AssertionFailed,
            "before it could be read back; nothing was typed",
        ),
        (refused(true), FailureCode::ElementNotFound, "other-field"),
        (
            nobody,
            FailureCode::ElementNotFound,
            "{ id=\"email\" } was tapped and did not take keyboard focus, so nothing was cleared: ",
        ),
    ] {
        let (d, asked) = android(clear.clone(), ok(matched()));
        let e = refusal(&d).await;
        assert_eq!(e.code, code, "{clear}: {}", e.message);
        assert!(e.message.contains(says), "{clear}: {}", e.message);
        if code == FailureCode::ElementNotFound {
            advises_on_android(&e);
        }
        assert_eq!(sent(&asked), (1, 0, 0), "{clear}");
    }
}

#[tokio::test]
async fn an_android_fill_with_no_text_is_read_off_its_clear() {
    let (d, asked) = android(cleared(), ok(matched()));
    let read = fill(&d, "").await.expect("emptied");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    assert_eq!(read.before().unwrap().chars, 7);
    assert_eq!(read.after().unwrap().chars, 0);
    assert_eq!(read.focus_judged(), Some(FocusJudged::In));
    assert_eq!(sent(&asked), (1, 0, 0));

    let mut masked = cleared();
    masked["masked"] = true.into();
    masked.as_object_mut().unwrap().remove("beforeLength");
    let (d, _) = android(masked, ok(matched()));
    let read = fill(&d, "").await.expect("emptied");
    assert!(read.after().unwrap().masked);

    let (d, asked) = android(not_read(), ok(matched()));
    let read = fill(&d, "").await.expect("the clear was sent");
    assert_eq!(read.read_outcome(), ReadOutcome::Unread);
    assert_eq!(read.unread_because(), Some("no_value"));
    assert_eq!(read.after(), None);
    assert_eq!(sent(&asked), (1, 0, 0));

    // a field that is to read other text is judged by the runner
    let (d, asked) = android(cleared(), ok(matched()));
    let ask = TypedAsk {
        reads: Some("+81".into()),
        ..TypedAsk::default()
    };
    d.fill("email", "", &ask).await.expect("read as asked");
    assert_eq!(sent(&asked), (1, 1, 0));
    assert_eq!(asked.lock().unwrap()[2].1["reads"], "+81");
}

#[tokio::test]
async fn typing_refused_after_an_android_clear_says_the_field_was_emptied() {
    let no_focus = json!({"error": "no_focused_field", "message": SAW}).to_string();
    for typed in [
        Answer::new("500 Internal Server Error", no_focus),
        ok(refused(true)),
    ] {
        let (d, asked) = android(cleared(), typed);
        let e = refusal(&d).await;
        assert_eq!(e.code, FailureCode::ElementNotFound);
        let told = "so nothing was typed: ";
        assert!(e.message.contains(told), "{}", e.message);
        let emptied = "The field was emptied first: it held 7 characters";
        assert!(e.message.contains(emptied), "{}", e.message);
        // the hint sends the reader to the elements on the screen
        assert!(e.message.contains("stored-value-marker"), "{}", e.message);
        advises_on_android(&e);
        assert_eq!(sent(&asked), (1, 1, 0));
    }
}

#[tokio::test]
async fn a_runner_that_does_not_say_what_it_is_gets_no_keys_and_is_asked_again() {
    let broke = Answer::new("500 Internal Server Error", r#"{"error":"boom"}"#);
    let paths = [
        ("/health", broke),
        ("/health", apple_health(OURS)),
        ("/fill", ok(matched())),
    ];
    let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
    let d = BindingDriver::new(port);
    let e = refusal(&d).await;
    assert_eq!(e.code, FailureCode::DriverError);
    let said = "fill: nothing was cleared or typed: ";
    assert!(e.message.starts_with(said), "{}", e.message);
    assert!(e.message.contains("boom"), "{}", e.message);
    assert_eq!(sent(&asked), (0, 0, 0));

    fill(&d, "abcdef").await.expect("the next one asks again");
    assert_eq!(sent(&asked), (0, 0, 1));
}

#[tokio::test]
async fn an_element_with_no_identifier_gets_no_request() {
    let (d, asked) = ios(ok(matched()));
    let ask = TypedAsk::default();
    let filled = d.fill("", "abcdef", &ask).await;
    let typed = d.input_text("abcdef", &ask, Some("")).await;
    for e in [filled, typed].map(|r| r.expect_err("nothing names the field")) {
        assert_eq!(
            (e.code, e.cause),
            (FailureCode::ElementNotFound, Cause::Flow)
        );
        assert!(e.message.contains("has no identifier"), "{}", e.message);
        assert!(e.message.ends_with("use inputText"), "{}", e.message);
    }
    assert_eq!(asked.methods(), Vec::<String>::new());
}

#[tokio::test]
async fn a_secret_is_in_no_part_of_a_failure() {
    const TEXT: &str = "hunter2-marker";
    const READS: &str = "reads-marker";
    let quoting = format!("{} and {READS} were in {OTHER_VALUE}", TEXT.to_uppercase());
    let ask = TypedAsk {
        reads: Some(READS.into()),
        secret: true,
        ..TypedAsk::default()
    };
    let mut elsewhere = refused(true);
    elsewhere["focused"]["identifier"] = quoting.as_str().into();
    let not_found = json!({"ok": false, "error": "not_found", "saw": quoting}).to_string();
    let boom = json!({"error": "boom", "message": quoting}).to_string();
    let no_focus = json!({"error": "no_focused_field", "message": quoting}).to_string();
    let lost = json!({"ok": false, "status": "focus_left", "deletes": 4, "clears": 1,
        "focusJudged": "in", "saw": quoting});
    let broken = |body: &String| Answer::new("500 Internal Server Error", body.clone());
    let cases = [
        ios(ok(elsewhere.clone())),
        ios(Answer::new("404 Not Found", not_found.clone())),
        ios(broken(&boom)),
        android(elsewhere, ok(matched())),
        android(lost, ok(matched())),
        android(cleared(), broken(&no_focus)),
        android(cleared(), broken(&boom)),
        // a body the runner client hands on as it is
        android(cleared(), Answer::new("404 Not Found", not_found)),
    ];
    for (i, (d, _)) in cases.iter().enumerate() {
        let e = d.fill("email", TEXT, &ask).await.expect_err("fails");
        let said = format!("{e:?}").to_lowercase();
        for hidden in [TEXT, READS, "stored-value-marker"] {
            assert!(!said.contains(hidden), "case {i}: {said}");
        }
    }

    // said as read when it is no secret: the screen is there to look at
    let (d, _) = ios(ok(refused(true)));
    let e = refusal(&d).await;
    assert!(e.message.contains("stored-value-marker"), "{}", e.message);
}
