//! The `/tap-by-id` answer is written by hand on each runner and read here
//! with optional fields, so a key spelled another way would be lost and not
//! refused.

use super::{BroughtIntoView, TapByIdAnswer, TapByIdFailed, TapByIdSeen};
use std::collections::BTreeSet;

const SWIFT: &str =
    include_str!("../../../../swift-bridge/Sources/SmixRunnerCore/TapByIdRoute.swift");
const KOTLIN: &str =
    include_str!("../../../../android-runner/app/src/main/kotlin/dev/smix/runner/GestureWire.kt");

/// Every key of the answer; a field added to it has to be named here.
fn keys() -> BTreeSet<String> {
    let whole = TapByIdAnswer {
        ok: true,
        looked_ms: Some(412),
        scroll: Some(BroughtIntoView {
            rounds: 8,
            swipes: 11,
            ms: 9_000,
        }),
        settle_ms: Some(310),
        seen: Some(TapByIdSeen::NotHittable),
        still_moving: true,
        time_ran_out: true,
        failed: Some(TapByIdFailed::Press),
    };
    let json = serde_json::to_value(whole).expect("serializes");
    let scroll = json["scroll"].as_object().expect("the swipes").clone();
    let top = json.as_object().expect("an object").clone();
    top.into_iter().chain(scroll).map(|(key, _)| key).collect()
}

fn between<'a>(source: &'a str, from: &str, to: &str) -> &'a str {
    let body = source.split_once(from).expect(from).1;
    body.split_once(to).expect(to).0
}

#[test]
fn the_swift_route_writes_the_keys_of_the_answer_and_no_other() {
    let response = between(
        SWIFT,
        "public static func response(_ a: Answer)",
        "public static func badRequest",
    );
    let parts: Vec<&str> = response.split("\":").collect();
    let written: BTreeSet<String> = parts[..parts.len() - 1]
        .iter()
        .filter_map(|before| before.rsplit_once('"'))
        .map(|(_, key)| key.to_string())
        .collect();
    assert_eq!(written, keys());
}

#[test]
fn the_kotlin_route_writes_the_keys_it_has_an_answer_for() {
    let body = between(KOTLIN, "fun tapByIdBody(", ".toString()");
    for key in ["ok", "lookedMs", "seen", "timeRanOut", "failed"] {
        assert!(keys().contains(key), "{key} is no key of the answer");
        assert!(
            body.contains(&format!("put(\"{key}\", ")),
            "tapByIdBody never writes `{key}`"
        );
    }
}

#[test]
fn what_the_last_look_saw_is_read_by_its_word() {
    let read = |body: &str| {
        serde_json::from_str::<TapByIdAnswer>(body)
            .expect("an answer")
            .seen
    };
    assert_eq!(
        read(r#"{"ok":false,"seen":"not-hittable"}"#),
        Some(TapByIdSeen::NotHittable)
    );
    assert_eq!(
        read(r#"{"ok":false,"seen":"nothing"}"#),
        Some(TapByIdSeen::Nothing)
    );
    assert_eq!(read(r#"{"ok":false}"#), None);
    assert_eq!(
        read(r#"{"ok":false,"seen":"raised"}"#),
        Some(TapByIdSeen::Unknown)
    );
}

#[test]
fn an_answer_without_still_moving_does_not_say_it() {
    let read = |body: &str| serde_json::from_str::<TapByIdAnswer>(body).expect("an answer");
    assert!(read(r#"{"ok":false,"seen":"not-hittable","stillMoving":true}"#).still_moving);
    let older = read(r#"{"ok":false,"seen":"not-hittable"}"#);
    assert!(!older.still_moving);
    let again = serde_json::to_string(&older).expect("serializes");
    assert!(!again.contains("stillMoving"), "{again}");
}

#[test]
fn the_swift_route_writes_the_words_the_answer_reads() {
    let seen = between(SWIFT, "public enum Seen", "}");
    for word in ["nothing", "not-hittable"] {
        let back: TapByIdSeen =
            serde_json::from_value(serde_json::json!(word)).expect("a word it reads");
        assert_ne!(back, TapByIdSeen::Unknown, "{word}");
        assert!(
            seen.contains(&format!("\"{word}\"")) || seen.contains(&format!("case {word}\n")),
            "the Swift route has no `{word}`: {seen}"
        );
    }
}
