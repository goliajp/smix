use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{
    ClearedBy, FocusJudged, IdentifiedBy, IncludeScope, Platform, ReadOutcome, TypedAsk, TypedRead,
};
use smix_selector::Selector;

use crate::a_fill_whose_field_is_absent_types_nothing::{asked, count, text};
use crate::text_tap_fixture::*;

const INPUT: &str = "abcdef";
const PLAIN: (&str, Option<&str>) = ("textField", None);
const SECURE: (&str, Option<&str>) = ("secureTextField", None);

struct Reread<'a> {
    by: Selector,
    values: [Option<&'a str>; 2],
    /// the raw type and the placeholder of the field at each reread
    nodes: [(&'a str, Option<&'a str>); 2],
    before_keys: Option<usize>,
    masked: bool,
    ask: TypedAsk,
    clear_first: bool,
}

fn moved() -> Value {
    json!({"ok": true, "readOutcome": "unread", "unreadBecause": "focus_moved",
        "beforeLength": 0, "typedLength": 6, "identifiedBy": "node",
        "focusJudged": "in"})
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
    let mut emptied = cleared();
    emptied["method"] = "select-delete".into();
    let typed = route(platform, false);
    let after_tree = |i: usize| {
        let (raw_type, placeholder) = case.nodes[i];
        let field = field_as(case.values[i], raw_type, placeholder);
        ok(json!(screen(vec![heading(platform), field])))
    };
    let r = stand_in(
        &view,
        &before,
        &[
            (typed, ok(answer)),
            ("/clear-text", ok(emptied)),
            ("/tree", after_tree(0)),
            ("/tree", after_tree(1)),
        ],
    );
    let read = driver(platform, &r)
        .fill_for(
            &case.by,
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
    assert_eq!(read.focus_judged(), Some(FocusJudged::In));
    assert_eq!(read.focus_not_judged(), None);
    read
}

fn reading(values: [Option<&str>; 2]) -> Reread<'_> {
    Reread {
        by: text("Email"),
        values,
        nodes: [PLAIN; 2],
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
        assert_eq!(read.warning(), None);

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
            let mut why = "the focus moved to another element after the keys".to_string();
            if let Some(n) = count {
                why.push_str(&format!("; {{ text=\"Email\" }} reads {n} characters"));
            }
            assert_eq!(read.why(), Some(why.as_str()));
        }
    }
}

#[tokio::test]
async fn rereading_uses_reads_and_withholds_secret_text() {
    for platform in BOTH {
        for secret in [false, true] {
            let case = Reread {
                ask: TypedAsk {
                    reads: Some("ABCDEF".into()),
                    secret,
                    ..TypedAsk::default()
                },
                ..reading([Some("ABCDEF"); 2])
            };
            let read = named_read(platform, case).await;
            assert_eq!(read.read_outcome(), ReadOutcome::Matched);
            let held = read.after().unwrap();
            assert_eq!(held.chars, 6);
            assert!(!held.masked);
            assert_eq!(held.text.as_deref(), (!secret).then_some("ABCDEF"));
            assert_eq!(read.secret(), secret);
        }
        let bullets = named_read(
            platform,
            Reread {
                masked: true,
                ask: TypedAsk {
                    reads: Some("ABCDEF".into()),
                    secret: false,
                    ..TypedAsk::default()
                },
                ..reading([Some("••••••"); 2])
            },
        )
        .await;
        assert_eq!(bullets.read_outcome(), ReadOutcome::Unread);
        assert_eq!(bullets.after(), None);
        let read = named_read(
            platform,
            Reread {
                ask: TypedAsk {
                    reads: Some("EXPECTED".into()),
                    secret: true,
                    ..TypedAsk::default()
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

const COUNTED: &str = "reads 6 characters";
const NOT_COMPARED: &str = "is a secure field, so its 6 characters were not compared with the text";
const ITS_PLACEHOLDER: &str = "reads its placeholder's own text";

#[tokio::test]
async fn a_field_is_matched_by_its_own_text_and_never_by_a_length() {
    let hinted = ("textField", Some(INPUT));
    let empty_secure = ("secureTextField", Some("PIN"));
    // the answer's `masked`, the field and its value at each reread, and
    // why it stays unread; nothing when it is matched
    let rows = [
        (true, [PLAIN; 2], "uvwxyz", Some(COUNTED)),
        (true, [SECURE; 2], "••••••", Some(NOT_COMPARED)),
        (false, [SECURE; 2], INPUT, Some(NOT_COMPARED)),
        (false, [hinted; 2], INPUT, Some(ITS_PLACEHOLDER)),
        (false, [PLAIN; 2], INPUT, None),
        (false, [SECURE, PLAIN], INPUT, Some(NOT_COMPARED)),
        (false, [hinted, PLAIN], INPUT, Some(ITS_PLACEHOLDER)),
        (true, [PLAIN; 2], INPUT, None),
        (true, [empty_secure; 2], "PIN", Some(ITS_PLACEHOLDER)),
    ];
    let (mut matched, mut unread) = (0, 0);
    for platform in BOTH {
        for (i, (masked, nodes, value, refused)) in rows.into_iter().enumerate() {
            let case = Reread {
                nodes,
                masked,
                ..reading([Some(value); 2])
            };
            let read = named_read(platform, case).await;
            let row = format!("{platform:?} row {i}: {read:?}");
            let Some(found) = refused else {
                assert_eq!(read.read_outcome(), ReadOutcome::Matched, "{row}");
                assert_eq!(read.identified_by(), Some(IdentifiedBy::Selector), "{row}");
                let held = read.after().unwrap();
                assert_eq!(held.text.as_deref(), Some(INPUT), "{row}");
                assert!(!held.masked, "{row}");
                matched += 1;
                continue;
            };
            assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{row}");
            assert_eq!(read.unread_because(), Some("focus_moved"), "{row}");
            assert_eq!(read.after(), None, "{row}");
            let why = format!(
                "the focus moved to another element after the keys; {{ text=\"Email\" }} {found}"
            );
            assert_eq!(read.why(), Some(why.as_str()), "{row}");
            unread += 1;
        }
    }
    assert_eq!((matched, unread), (4, 14));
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
    // the reading made anew still says how the field was emptied
    assert_eq!(unknown.cleared_by(), Some(ClearedBy::SelectDelete));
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

#[tokio::test]
async fn a_field_whose_focus_was_never_judged_is_not_read_again() {
    let field = field(Some(INPUT));
    let view = screen(vec![field.clone()]);
    let mut walked = 0;
    for platform in BOTH {
        for word in [
            None,
            Some("tappedNotSeen"),
            Some("noFocusSeen"),
            Some("sideways"),
        ] {
            let mut answer = moved();
            match word {
                Some(word) => answer["focusJudged"] = word.into(),
                None => drop(answer.as_object_mut().unwrap().remove("focusJudged")),
            }
            let typed = route(platform, false);
            let r = stand_in(&view, &field, &[(typed, ok(answer))]);
            let ask = TypedAsk::default();
            let read = driver(platform, &r)
                .fill_for(&id("email"), INPUT, &ask, None, false, Duration::ZERO)
                .await
                .unwrap();
            assert_eq!(read.read_outcome(), ReadOutcome::Unread, "{word:?}");
            assert_eq!(read.unread_because(), Some("focus_moved"), "{word:?}");
            assert!(read.focus_not_judged().is_some(), "{word:?}");
            let requests = asked(&r);
            assert_eq!(count(&requests, typed), 1, "{requests:?}");
            let writing = requests.iter().position(|(p, _)| p == typed).unwrap();
            assert_eq!(count(&requests[writing + 1..], "/tree"), 0, "{requests:?}");
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
}

#[tokio::test]
async fn an_android_state_is_not_read_as_what_the_field_holds() {
    // the element named by its id says for its state the very text typed
    let rows = [
        (Platform::Android, "other", ReadOutcome::Unread),
        (Platform::Android, "textField", ReadOutcome::Matched),
        // no reader on iOS gives a state in the value
        (Platform::Ios, "other", ReadOutcome::Matched),
    ];
    for (platform, raw_type, outcome) in rows {
        let case = Reread {
            by: id("email"),
            nodes: [(raw_type, None); 2],
            ..reading([Some(INPUT); 2])
        };
        let read = named_read(platform, case).await;
        assert_eq!(read.read_outcome(), outcome, "{platform:?} {raw_type}");
        if outcome == ReadOutcome::Unread {
            let why = "the focus moved to another element after the keys";
            assert_eq!(read.why(), Some(why));
        }
    }
}
