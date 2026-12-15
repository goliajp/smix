use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{
    FocusJudged, FocusNotJudged, IdentifiedBy, IncludeScope, Platform, ReadOutcome, TypedAsk,
    TypedRead,
};
use smix_selector::Selector;

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, text};
use crate::text_tap_fixture::*;

const INPUT: &str = "abcdef";
const NOTE: &str = "what the tap matched was not in the runner's view of the screen after the tap, so it was not checked that the focus was in { text=\"Email\" }";

struct Reread<'a> {
    values: [Option<&'a str>; 2],
    before_keys: Option<usize>,
    masked: bool,
    ask: TypedAsk,
    clear_first: bool,
}

fn moved() -> Value {
    json!({"ok": true, "readOutcome": "unread", "unreadBecause": "focus_moved",
        "beforeLength": 0, "typedLength": 6, "identifiedBy": "node",
        "focusJudged": "tappedNotSeen"})
}

async fn named_read(platform: Platform, case: Reread<'_>) -> TypedRead {
    let before = field(None);
    let view = screen(vec![heading(platform), before.clone()]);
    let answer = {
        let mut body = moved();
        body["masked"] = case.masked.into();
        body["beforeLength"] = json!(case.before_keys);
        body
    };
    let typed = route(platform, false);
    let after_tree = |value| ok(json!(screen(vec![heading(platform), field(value)])));
    let r = stand_in(
        &view,
        &before,
        &[
            (typed, ok(answer)),
            ("/clear-text", ok(cleared())),
            ("/tree", after_tree(case.values[0])),
            ("/tree", after_tree(case.values[1])),
        ],
    );
    let read = driver(platform, &r)
        .fill_for(
            &text("Email"),
            INPUT,
            &case.ask,
            Some(IncludeScope::AllWindows),
            case.clear_first,
            Duration::ZERO,
        )
        .await
        .expect("a focus-moved read is never a differs failure");
    let requests = asked(&r);
    assert_eq!(count(&requests, typed), 1, "{requests:?}");
    let writing = requests.iter().position(|(p, _)| p == typed).unwrap();
    assert_eq!(count(&requests[..writing], "/tree"), 1, "{requests:?}");
    assert_eq!(count(&requests[writing + 1..], "/tree"), 2, "{requests:?}");
    let trees: Vec<_> =
        r.1.targets()
            .into_iter()
            .filter(|path| path.starts_with("GET /tree?"))
            .collect();
    assert_eq!(trees.len(), 3, "{trees:?}");
    assert!(
        trees.iter().all(|p| p.contains("include=all-windows")),
        "{trees:?}"
    );
    assert_eq!(read.focus_judged(), Some(FocusJudged::TappedNotSeen));
    assert_eq!(read.focus_not_judged(), Some(FocusNotJudged::TappedNotSeen));
    read
}

fn reading(values: [Option<&str>; 2]) -> Reread<'_> {
    Reread {
        values,
        before_keys: Some(0),
        masked: false,
        ask: TypedAsk::default(),
        clear_first: false,
    }
}

#[tokio::test]
async fn the_named_field_is_read_twice_and_matches_only_an_equal_value_with_known_empty_before() {
    for platform in BOTH {
        let read = named_read(platform, reading([Some(INPUT); 2])).await;
        assert_eq!(read.read_outcome(), ReadOutcome::Matched);
        assert_eq!(read.identified_by(), Some(IdentifiedBy::Selector));
        assert_eq!(read.after().unwrap().chars, 6);
        assert_eq!(read.after().unwrap().text.as_deref(), Some(INPUT));
        assert_eq!(read.why(), None);
        assert_eq!(read.warning(), Some(NOTE));

        for (first, second, before, count) in [
            (Some("a"), Some("a"), Some(0), Some(1)),
            (Some("abc"), Some(INPUT), Some(0), Some(6)),
            (Some(INPUT), Some(INPUT), None, Some(6)),
            (Some(INPUT), Some(INPUT), Some(2), Some(6)),
            (Some(INPUT), None, Some(0), None),
            (Some(""), Some(""), Some(0), Some(0)),
        ] {
            let case = Reread {
                before_keys: before,
                ..reading([first, second])
            };
            let read = named_read(platform, case).await;
            assert_eq!(read.read_outcome(), ReadOutcome::Unread);
            assert_eq!(read.unread_because(), Some("focus_moved"));
            assert_eq!(read.identified_by(), Some(IdentifiedBy::Node));
            assert_eq!(read.before().map(|held| held.chars), before);
            assert_eq!(read.after(), None);
            assert_eq!(read.warning(), None);
            let mut why = format!("{NOTE}; the focus moved to another element after the keys");
            if let Some(n) = count {
                why.push_str(&format!("; {{ text=\"Email\" }} reads {n} characters"));
            }
            assert_eq!(read.why(), Some(why.as_str()));
        }
    }
}

#[tokio::test]
async fn rereading_uses_reads_and_withholds_masked_or_secret_text() {
    for platform in BOTH {
        for (masked, secret, value) in [
            (false, false, "ABCDEF"),
            (false, true, "ABCDEF"),
            (true, false, "••••••"),
        ] {
            let case = Reread {
                masked,
                ask: TypedAsk {
                    reads: Some("ABCDEF".into()),
                    secret,
                },
                ..reading([Some(value); 2])
            };
            let read = named_read(platform, case).await;
            assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            let held = read.after().unwrap();
            assert_eq!(held.chars, 6);
            assert_eq!(held.masked, masked);
            assert_eq!(held.text.as_deref(), (!(masked || secret)).then_some(value));
            assert_eq!(read.secret(), secret);
        }
        let read = named_read(
            platform,
            Reread {
                ask: TypedAsk {
                    reads: Some("EXPECTED".into()),
                    secret: true,
                },
                ..reading([Some(INPUT); 2])
            },
        )
        .await;
        assert_eq!(read.read_outcome(), ReadOutcome::Unread);
        assert_eq!(read.typed_chars(), 8);
        assert!(read.secret());
        assert_eq!(serde_json::to_value(read).unwrap()["withReads"], true);
    }
}

#[tokio::test]
async fn android_keeps_the_pre_clear_count_but_judges_with_the_empty_pre_key_read() {
    let read = named_read(
        Platform::Android,
        Reread {
            clear_first: true,
            ..reading([Some(INPUT); 2])
        },
    )
    .await;
    assert_eq!(read.before().unwrap().chars, 7);
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    let unknown = named_read(
        Platform::Android,
        Reread {
            clear_first: true,
            before_keys: None,
            ..reading([Some(INPUT); 2])
        },
    )
    .await;
    assert_eq!(unknown.before().unwrap().chars, 7);
    assert_eq!(unknown.read_outcome(), ReadOutcome::Unread);
}

async fn reads_after_answer(platform: Platform, selector: Selector, reason: &str) -> usize {
    let field = field(None);
    let view = screen(vec![field.clone()]);
    let mut answer = moved();
    answer["unreadBecause"] = reason.into();
    let typed = route(platform, false);
    let r = stand_in(&view, &field, &[(typed, ok(answer))]);
    let read = driver(platform, &r)
        .fill_for(
            &selector,
            INPUT,
            &TypedAsk::default(),
            None,
            false,
            Duration::ZERO,
        )
        .await
        .unwrap();
    assert_eq!(read.unread_because(), Some(reason));
    let requests = asked(&r);
    assert_eq!(count(&requests, typed), 1);
    let writing = requests.iter().position(|(p, _)| p == typed).unwrap();
    count(&requests[writing + 1..], "/tree")
}

#[tokio::test]
async fn focused_and_other_unread_reasons_do_not_read_the_field_afterward() {
    for platform in BOTH {
        assert_eq!(
            reads_after_answer(platform, focused(), "focus_moved").await,
            0
        );
        assert_eq!(
            reads_after_answer(platform, id("email"), "no_value").await,
            0
        );
    }
    assert_eq!(
        reads_after_answer(Platform::Android, id("email"), "field_left").await,
        0
    );
}
