use super::*;
use serde_json::json;

const N: usize = READ_TEXT_SHOWN;
const F: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

fn differs_of(text: String, runner_chars: usize) -> TypedRead {
    TypedRead::differs(TypedFacts {
        after: Some(Held::shown(runner_chars, false, Some(text))),
        typed_chars: 3,
        ..TypedFacts::default()
    })
}

fn shown(text: &str) -> String {
    Held::shown(0, false, Some(text.to_string())).text.unwrap()
}

// the cases are built on a shown length of tens: a changed constant stops
// the build here, not at a case
const _: () = assert!(N.is_multiple_of(5) && N.is_multiple_of(2));

#[test]
fn a_long_ascii_reading_is_cut_and_says_its_total() {
    // (a) and (b)
    let long = differs_of("x".repeat(N + 250), N + 250);
    assert_eq!(
        long.after().unwrap().text.as_ref().unwrap().chars().count(),
        N
    );
    assert!(long.after().unwrap().truncated);
    let message = long.sentence("fill");
    assert_eq!(
        message
            .matches(&format!("truncated, {} characters in total", N + 250))
            .count(),
        1,
        "{message}"
    );
    assert!(!message.contains(&"x".repeat(N + 1)), "{message}");
    let whole = differs_of("x".repeat(N), N);
    assert!(!whole.after().unwrap().truncated);
    assert!(!serde_json::to_string(&whole).unwrap().contains("truncated"));
    let message = whole.sentence("fill");
    assert!(!message.contains("truncated"), "{message}");
    assert_eq!(
        message.matches(&format!("({N} characters)")).count(),
        1,
        "{message}"
    );
}

#[test]
fn cjk_is_cut_by_scalar_not_by_byte() {
    // (c)
    let (text, total) = cut_for_showing(&"漢".repeat(N + 1));
    assert_eq!(text.chars().count(), N);
    assert_eq!(text.len(), 3 * N);
    assert_eq!(total, Some(N + 1));
}

#[test]
fn families_cut_on_a_boundary_say_the_hosts_count_only() {
    // (d): the runner's length is UTF-16 units
    let typed = differs_of(F.repeat(N + 1), 8 * (N + 1));
    let after = typed.after().unwrap();
    assert_eq!(after.text.as_ref().unwrap(), &F.repeat(N / 5));
    let message = typed.sentence("fill");
    assert!(
        message.contains(&format!("truncated, {} characters in total", 5 * (N + 1))),
        "{message}"
    );
    assert_eq!(
        message.matches(&(8 * (N + 1)).to_string()).count(),
        0,
        "{message}"
    );
    assert_eq!(message.matches("characters)").count(), 0, "{message}");
    // (i)
    let (whole, total) = cut_for_showing(&F.repeat(N / 5));
    assert_eq!((whole, total), (F.repeat(N / 5), None));
}

#[test]
fn a_cut_steps_back_out_of_a_joined_or_modified_character() {
    // (e) families offset by one
    let text = shown(&format!("a{}", F.repeat(N)));
    assert_eq!(text.chars().count(), N - 4);
    assert_eq!(text.chars().last(), Some('\u{1F467}'));
    assert_eq!(
        cut_for_showing(&format!("a{}", F.repeat(N))).1,
        Some(1 + 5 * N)
    );
    // (f) skin tone
    let (text, total) = cut_for_showing(&format!("a{}", "👍🏽".repeat(N)));
    assert_eq!(text.chars().count(), N - 1);
    assert_eq!(text.chars().last(), Some('\u{1F3FD}'));
    assert_eq!(total, Some(1 + 2 * N));
    // (g) combining accent
    let text = shown(&format!("a{}", "e\u{0301}".repeat(N)));
    assert_eq!(text.chars().count(), N - 1);
    assert_eq!(text.chars().last(), Some('\u{0301}'));
    // (h) variation selector
    let text = shown(&format!("a{}", "\u{2764}\u{FE0F}".repeat(N)));
    assert_eq!(text.chars().count(), N - 1);
    assert_eq!(text.chars().last(), Some('\u{FE0F}'));
}

#[test]
fn the_step_back_is_bounded_and_flags_are_outside_the_list() {
    // (j) one letter under more marks than the step back reaches
    let text = format!(
        "{}e{}{}",
        "x".repeat(N - CUT_BACK_OFF - 4),
        "\u{0301}".repeat(2 * CUT_BACK_OFF + 8),
        "x".repeat(10)
    );
    assert_eq!(shown(&text).chars().count(), N - CUT_BACK_OFF);
    // (k) a flag is two regional indicators and may be cut between them
    let text = shown(&format!("a{}", "🇯🇵".repeat(N)));
    assert_eq!(text.chars().count(), N);
    assert_eq!(text.chars().last(), Some('\u{1F1EF}'));
}

fn facts(after: Option<Held>, secret: bool) -> TypedFacts {
    TypedFacts {
        before: Some(Held::shown(0, false, None)),
        after,
        typed_chars: 3,
        secret,
        ..TypedFacts::default()
    }
}

#[test]
fn read_and_last_reads_come_from_the_reading_alone() {
    let plain = TypedRead::differs(facts(
        Some(Held::shown(3, false, Some("abd".into()))),
        false,
    ));
    assert_eq!(plain.read_value().unwrap().json(), &json!("abd"));
    let masked = TypedRead::differs(facts(Some(Held::shown(4, true, None)), false));
    assert_eq!(masked.read_value().unwrap(), ReadValue::chars(4));
    let secret = plain.clone().without_text();
    assert_eq!(secret.read_value().unwrap(), ReadValue::chars(3));
    let remains = TypedRead::not_empty(
        facts(None, false),
        Some(Held::shown(2, false, Some("zz".into()))),
        2,
    );
    assert_eq!(remains.read_value().unwrap().json(), &json!("zz"));
    let matched = TypedRead::matched(facts(Some(Held::shown(3, false, None)), false));
    assert_eq!(matched.read_value(), None);

    let changing = TypedRead::still_changing(
        facts(Some(Held::shown(3, false, Some("abc".into()))), false),
        Held::shown(2, false, Some("ab".into())),
    );
    let [older, newer] = changing.last_reads().expect("two reads");
    assert_eq!((older.json(), newer.json()), (&json!("ab"), &json!("abc")));
    assert_eq!(
        changing.why(),
        Some("the field still changed after 3 s: it read \"ab\" and then \"abc\"")
    );
    let hidden = changing.without_text();
    let [older, newer] = hidden.last_reads().unwrap();
    assert_eq!((older, newer), (ReadValue::chars(2), ReadValue::chars(3)));
    assert!(!hidden.why().unwrap().contains("ab"), "{:?}", hidden.why());

    let others = [
        "no_value",
        "field_left",
        "focus_moved",
        "read_failed",
        "same_as_placeholder",
    ]
    .map(|w| TypedRead::unread_for(facts(None, false), w, "why".into()));
    let mut walked = 0;
    for r in others
        .iter()
        .chain([&TypedRead::older_runner(), &TypedRead::unread("nothing")])
    {
        assert_eq!(r.last_reads(), None, "{r:?}");
        assert_eq!(r.read_value(), None, "{r:?}");
        walked += 1;
    }
    assert_eq!(walked, 7);
    assert_eq!(
        serde_json::to_string(&plain)
            .unwrap()
            .matches("\"text\"")
            .count(),
        0
    );
}

#[test]
fn a_reading_from_an_older_runner_has_no_lengths_and_warns() {
    let older = TypedRead::older_runner();
    assert_eq!(older.read_outcome(), ReadOutcome::Unread);
    assert_eq!((older.before(), older.after()), (None, None));
    let warning = older.warning().unwrap();
    assert!(
        warning.ends_with(&format!(
            "replace it with {}",
            crate::bring_up::REPLACE_RUNNER
        )),
        "{warning}"
    );
    let json = serde_json::to_value(&older).unwrap();
    assert_eq!(json["before"], serde_json::Value::Null);
}

#[test]
fn a_focus_that_was_not_judged_is_said_on_every_outcome() {
    let said = "text: \"Email\"";
    let unread = TypedRead::unread_for(
        facts(None, false),
        "no_value",
        "the field has no value the runner can read".into(),
    )
    .with_focus_not_judged(FocusNotJudged::NoFocusSeen, said);
    let why = unread.why().unwrap();
    let focus = unread.focus_sentence().unwrap();
    assert_eq!(
        why,
        format!("{focus}; the field has no value the runner can read")
    );
    assert!(
        focus.ends_with("the focus was in text: \"Email\""),
        "{focus}"
    );
    let matched = TypedRead::matched(facts(Some(Held::shown(3, false, None)), false))
        .with_focus_not_judged(FocusNotJudged::NotFoundAgain, said);
    assert_eq!(
        (matched.why(), matched.warning()),
        (None, Some(matched.focus_sentence().unwrap().as_str()))
    );
    let differs = TypedRead::differs(facts(
        Some(Held::shown(3, false, Some("abd".into()))),
        false,
    ))
    .with_focus_not_judged(FocusNotJudged::TappedNotSeen, said);
    let message = differs.sentence("fill");
    assert!(
        message.ends_with(&format!(" [{}]", differs.focus_sentence().unwrap())),
        "{message}"
    );
    assert!(message.contains("\"abd\""), "{message}");
}

#[test]
fn the_focus_words_are_read_and_judged() {
    assert_eq!(FocusJudged::of_wire("tappedNotSent"), None);
    assert_eq!(FocusJudged::of_wire("sideways"), None);
    let all = [
        FocusJudged::In,
        FocusJudged::InBox,
        FocusJudged::NoFocusSeen,
        FocusJudged::TappedNotSeen,
        FocusJudged::BoxHoldsNoField,
        FocusJudged::Elsewhere,
        FocusJudged::TappedNotSent,
    ];
    assert_eq!(all.iter().filter(|j| j.judged()).count(), 2);
    assert_eq!(
        focus_judged_of(TappedSaid::NotFoundAgain, Some("inBox")),
        (None, Some(FocusJudged::InBox))
    );
    assert_eq!(
        focus_judged_of(TappedSaid::NotAsked, Some("noFocusSeen")),
        (None, None)
    );
    assert_eq!(
        FocusJudged::of_wire("elsewhere"),
        Some(FocusJudged::Elsewhere)
    );
}

#[test]
fn a_target_sent_is_judged_by_the_runners_word_alone() {
    use FocusJudged as J;
    use FocusNotJudged as N;
    let rows = [
        (Some("in"), (None, Some(J::In))),
        (Some("inBox"), (None, Some(J::InBox))),
        (
            Some("noFocusSeen"),
            (Some(N::NoFocusSeen), Some(J::NoFocusSeen)),
        ),
        (
            Some("tappedNotSeen"),
            (Some(N::TappedNotSeen), Some(J::TappedNotSeen)),
        ),
        (Some("elsewhere"), (Some(N::Elsewhere), Some(J::Elsewhere))),
        (
            Some("boxHoldsNoField"),
            (Some(N::NoPositiveWord), Some(J::BoxHoldsNoField)),
        ),
        (Some("sideways"), (Some(N::NoPositiveWord), None)),
        (None, (Some(N::NoPositiveWord), None)),
    ];
    for tapped in [TappedSaid::Sent, TappedSaid::NotFoundAgain] {
        assert!(tapped.target_sent(), "{tapped:?}");
        for (word, want) in rows {
            assert_eq!(focus_judged_of(tapped, word), want, "{tapped:?} {word:?}");
        }
    }
    assert!(!TappedSaid::NotAsked.target_sent());
    assert_eq!(
        focus_judged_of(TappedSaid::NotAsked, Some("elsewhere")),
        (None, None)
    );
}

#[test]
fn a_fill_refused_after_its_clear_keeps_what_the_field_held_and_why() {
    let before = Some(Held::shown(7, false, None));
    let read = TypedRead::refused_after_clear(before, 1, true, "emptied first".into());
    assert_eq!(read.read_outcome(), ReadOutcome::Unread);
    assert_eq!(read.before().unwrap().chars, 7);
    assert_eq!((read.clears(), read.secret()), (Some(1), true));
    assert_eq!(read.why(), Some("emptied first"));
    assert_eq!(read.read_value(), None);
}

#[test]
fn a_reading_whose_focus_was_not_judged_warns_with_its_own_reason() {
    let because =
        |word: &str| TypedRead::unread_for(facts(None, false), word, "old text may remain".into());
    let unjudged = because(FOCUS_NOT_JUDGED);
    assert_eq!(unjudged.why(), Some("old text may remain"));
    assert_eq!(unjudged.warning(), unjudged.why());
    assert_eq!(because("no_value").warning(), None);
    let said = "id: \"email\"";
    let mut sentences = Vec::new();
    for not in [FocusNotJudged::Elsewhere, FocusNotJudged::NoPositiveWord] {
        let read = because(FOCUS_NOT_JUDGED).with_focus_not_judged(not, said);
        let focus = read.focus_sentence().unwrap();
        assert_eq!(read.why().unwrap(), format!("{focus}; old text may remain"));
        assert_eq!(read.warning(), read.why());
        sentences.push(focus);
    }
    assert_eq!(
        sentences,
        [
            "another element held the keyboard focus when the runner looked after the tap, so the \
             focus was not seen in id: \"email\"",
            "the runner did not say that the keyboard focus was in id: \"email\", so it was not \
             checked",
        ]
    );
}

#[test]
fn tapped_names_only_what_it_has_and_words_skip_fields() {
    assert_eq!(Tapped::of("", "", None), None);
    let words = Tapped::of("", "", Some("Email")).unwrap();
    assert_eq!(
        serde_json::to_value(&words).unwrap(),
        json!({"text": "Email"})
    );
    let named = Tapped::of("email", "Email", None).unwrap();
    assert_eq!(
        serde_json::to_string(&named).unwrap(),
        r#"{"identifier":"email","label":"Email"}"#
    );
    assert_eq!(
        serde_json::to_string(&named.clone().with_point([0.5, 0.25])).unwrap(),
        r#"{"identifier":"email","label":"Email","point":[0.5,0.25]}"#
    );
    // shared is said only when true
    assert_eq!(
        serde_json::to_string(&named.clone().shared(false)).unwrap(),
        r#"{"identifier":"email","label":"Email"}"#
    );
    assert_eq!(
        serde_json::to_string(&named.shared(true)).unwrap(),
        r#"{"identifier":"email","label":"Email","shared":true}"#
    );
    let mut none = Vec::new();
    for role in smix_screen::Role::ALL {
        match words_of(Some("Email"), Some(role), None, None) {
            Some(t) => assert_eq!(t, "Email"),
            None => none.push(format!("{role:?}")),
        }
    }
    assert_eq!(none, ["TextField", "SecureTextField", "SearchField"]);
    assert_eq!(smix_screen::Role::ALL.len() - none.len(), 25);
    assert_eq!(words_of(Some("Email"), None, None, None), Some("Email"));
    let st = Some(smix_screen::Role::StaticText);
    assert_eq!(words_of(Some("Email"), st, Some("x"), None), None);
    assert_eq!(words_of(Some("Email"), st, None, Some("x")), None);
    assert_eq!(words_of(None, st, None, None), None);
}

#[test]
fn an_ask_printed_for_debugging_says_there_is_a_reading_and_not_which() {
    let ask = |reads: Option<&str>, secret| TypedAsk {
        reads: reads.map(str::to_string),
        secret,
        key_events: false,
    };
    for secret in [false, true] {
        let given = ask(Some("hunter2"), secret);
        assert_eq!(
            format!("{given:?}"),
            format!("TypedAsk {{ reads: Some(..), secret: {secret}, key_events: false }}")
        );
        assert!(!format!("{given:#?}").contains("hunter2"));
    }
    assert_eq!(
        format!("{:?}", ask(None, false)),
        "TypedAsk { reads: None, secret: false, key_events: false }"
    );
}

#[test]
fn a_reading_printed_for_debugging_says_its_lengths_and_not_its_text() {
    let held = Held::shown(14, false, Some("hunter2-secret".into()));
    let read = TypedRead::differs(TypedFacts {
        after: Some(held.clone()),
        typed_chars: 9,
        ..TypedFacts::default()
    });
    for said in [format!("{held:?}"), format!("{read:?}")] {
        assert!(!said.contains("hunter2"), "{said}");
        for other in ["chars: 14", "masked: false", "text: Some(", "truncated"] {
            assert!(said.contains(other), "{other} is missing: {said}");
        }
    }
    assert!(format!("{:?}", held.without_text()).contains("text: None"));
    let said = format!("{read:?}");
    for other in ["Differs", "typed_chars: 9", "why: Some(", "secret: false"] {
        assert!(said.contains(other), "{other} is missing: {said}");
    }
}

const CLEARED_BY_A_SET: &str = "The field was cleared by setting its text; a keyboard that has just \
     started can refuse the first keys typed after that. Fill it again, or fill it without reads: \
     the runner then types missing keys again";

#[test]
fn only_keys_typed_with_reads_after_a_set_can_have_been_refused() {
    let read = |with_reads| {
        TypedRead::differs(TypedFacts {
            after: Some(Held::shown(2, false, Some("cd".into()))),
            typed_chars: 4,
            with_reads,
            ..TypedFacts::default()
        })
    };
    let all = [
        ClearedBy::SelectDelete,
        ClearedBy::SetText,
        ClearedBy::KeyEvents,
        ClearedBy::AlreadyEmpty,
    ];
    for by in all {
        assert_eq!(ClearedBy::of_wire(by.as_str()), Some(by));
        assert_eq!(json!(by), by.as_str());
        for with_reads in [true, false] {
            for typed in [true, false] {
                let plain = read(with_reads);
                let got = read(with_reads).with_cleared_by(by, typed);
                let told = with_reads && typed && by == ClearedBy::SetText;
                let said = |words: &str| match told {
                    true => format!("{words}. {CLEARED_BY_A_SET}"),
                    false => words.to_string(),
                };
                let at = format!("{by:?} {with_reads} {typed}");
                assert_eq!(got.sentence("fill"), said(&plain.sentence("fill")), "{at}");
                assert_eq!(got.why().unwrap(), said(plain.why().unwrap()), "{at}");
                assert_eq!(got.cleared_by(), Some(by));
            }
        }
    }
    assert_eq!(ClearedBy::of_wire("none"), None);
    let stands = TypedRead::matched(TypedFacts {
        with_reads: true,
        ..TypedFacts::default()
    })
    .with_cleared_by(ClearedBy::SetText, true);
    assert_eq!((stands.why(), stands.warning()), (None, None));
    assert_eq!(json!(stands)["clearedBy"], "set-text");
    assert!(json!(read(true)).get("clearedBy").is_none());
}
