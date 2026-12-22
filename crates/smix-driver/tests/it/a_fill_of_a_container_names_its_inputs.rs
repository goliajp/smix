//! A fill can name a container that holds several inputs, and the app then
//! decides which of them the tap focuses. A refusal names each of them, and
//! a fill that went in says which one took the text.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::{Platform, ReadOutcome, TypedAsk, TypedRead};
use smix_screen::{A11yNode, Rect, Role};
use smix_selector_resolver::failure::ExpectationFailure;

use crate::a_fill_says_what_its_clear_did::failed;
use crate::a_fill_whose_field_is_absent_types_nothing::node;
use crate::plain_runner::Answer;
use crate::text_tap_fixture::*;

const EDIT_TEXT: &str = "android.widget.EditText";
const LOOK: Duration = Duration::ZERO;
const NAME_ONE: &str = "name one of them";
const NO_NAME: &str = "name one of them, once each that has no name of its own has an identifier";

/// Row `i` of the container: at y 100 + 60 i, 300 by 40.
fn row(i: usize, role: Role, id: Option<&str>) -> A11yNode {
    let bounds = Rect {
        x: 40.0,
        y: 100.0 + 60.0 * i as f64,
        w: 300.0,
        h: 40.0,
    };
    let mut input = node(None, EDIT_TEXT, bounds, vec![]);
    input.role = Some(role);
    input.identifier = id.map(String::from);
    input
}

fn frame(i: usize) -> Value {
    json!([40, 100 + 60 * i, 300, 40])
}

fn form(inputs: Vec<A11yNode>) -> A11yNode {
    let bounds = Rect {
        x: 20.0,
        y: 80.0,
        w: 360.0,
        h: 300.0,
    };
    let mut form = node(None, "android.view.ViewGroup", bounds, inputs);
    form.identifier = Some("form".into());
    form
}

/// A native field beside a Compose one that has a role of its own.
fn native_and_compose() -> Vec<A11yNode> {
    vec![
        row(0, Role::TextField, Some("email")),
        row(1, Role::Picker, Some("country")),
    ]
}

fn two_plain() -> Vec<A11yNode> {
    vec![row(0, Role::TextField, None), row(1, Role::TextField, None)]
}

fn view_of(inputs: Vec<A11yNode>) -> (A11yNode, A11yNode) {
    let form = form(inputs);
    (screen(vec![form.clone()]), form)
}

fn ask(secret: bool) -> TypedAsk {
    TypedAsk {
        secret,
        ..TypedAsk::default()
    }
}

async fn fill(
    platform: Platform,
    inputs: Vec<A11yNode>,
    answer: Answer,
    secret: bool,
) -> Result<TypedRead, ExpectationFailure> {
    let (view, land) = view_of(inputs);
    let r = stand_in(&view, &land, &[(route(platform, false), answer)]);
    driver(platform, &r)
        .fill_for(&id("form"), "abcdef", &ask(secret), None, false, LOOK)
        .await
}

/// An answer that judged the focus in the target, and names it when given.
fn landed(focused: Option<Value>) -> Answer {
    let mut body = matched();
    if let Some(focused) = focused {
        body["focused"] = focused;
    }
    ok(body)
}

fn held_by(id: &str, frame: Value) -> Option<Value> {
    Some(json!({"identifier": id, "type": EDIT_TEXT, "frame": frame}))
}

async fn warning(platform: Platform, inputs: Vec<A11yNode>, focused: Option<Value>) -> String {
    let read = fill(platform, inputs, landed(focused), false)
        .await
        .expect("the text went in");
    assert_eq!(read.read_outcome(), ReadOutcome::Matched);
    read.warning().unwrap_or_default().to_string()
}

/// Every refusal a runner's answer can end in, by route.
fn refusals(platform: Platform, clear: bool) -> Vec<Answer> {
    let mut named_twice = refused(false);
    named_twice["sharedName"] = true.into();
    let mut gone = refused(false);
    gone["tappedSeen"] = false.into();
    let mut answers: Vec<Answer> = [refused(true), refused(false), named_twice, gone]
        .into_iter()
        .map(ok)
        .collect();
    match (platform, clear) {
        (Platform::Ios, _) => answers.push(ok(
            json!({"ok": false, "error": "focus_not_seen", "waitedMs": 6000, "saw": "no element"}),
        )),
        (Platform::Android, false) => answers.push(failed(
            json!({"error": "no_focused_field", "message": "no editable field", "windows": []}),
        )),
        (Platform::Android, true) => answers.push(ok(
            json!({"ok": false, "status": "no_focused_field", "deletes": 0, "clears": 0,
            "saw": "no editable field"}),
        )),
    }
    answers
}

#[tokio::test]
async fn a_refusal_names_every_input_of_the_container() {
    const BOTH_NAMED: &str =
        "{ id=\"form\" } holds 2 inputs, { id=\"email\" } and { id=\"country\" }: ";
    let mut walked = 0;
    for platform in BOTH {
        for clear in [false, true] {
            for (i, answer) in refusals(platform, clear).into_iter().enumerate() {
                let (view, land) = view_of(native_and_compose());
                let r = stand_in(&view, &land, &[(route(platform, clear), answer)]);
                let d = driver(platform, &r);
                let e = if clear {
                    d.clear(&id("form"), &ask(false), None, LOOK).await.err()
                } else {
                    d.fill_for(&id("form"), "abcdef", &ask(false), None, false, LOOK)
                        .await
                        .err()
                }
                .expect("nothing took the focus");
                assert!(
                    e.message.ends_with(&format!("{BOTH_NAMED}{NAME_ONE}")),
                    "{platform:?} clear {clear} refusal {i}: {}",
                    e.message
                );
                walked += 1;
            }
        }
    }
    assert_eq!(walked, 20);
}

#[tokio::test]
async fn a_refusal_whose_name_was_withheld_names_them_too() {
    for platform in BOTH {
        let pickers = vec![
            row(0, Role::Picker, Some("country")),
            row(1, Role::Picker, Some("city")),
        ];
        let (mut view, land) = view_of(pickers);
        let mut caption = heading(platform);
        caption.identifier = Some("form".into());
        view.children.push(caption);
        let r = stand_in(
            &view,
            &land,
            &[(route(platform, false), ok(refused(false)))],
        );
        let e = driver(platform, &r)
            .fill_for(&id("form"), "abcdef", &ask(false), None, false, LOOK)
            .await
            .expect_err("nothing took the focus");
        assert!(e.message.contains("carries its name too"), "{}", e.message);
        assert!(
            e.message.contains("{ id=\"country\" } and { id=\"city\" }"),
            "{platform:?}: {}",
            e.message
        );
    }
}

#[tokio::test]
async fn a_fill_that_went_in_warns_of_the_others_and_names_the_one_that_took_it() {
    for platform in BOTH {
        for (i, name) in ["email", "country"].into_iter().enumerate() {
            // moved up by the keyboard: its identifier still tells it
            let focused = held_by(name, json!([40, 10, 300, 40]));
            assert_eq!(
                warning(platform, native_and_compose(), focused).await,
                format!(
                    "{{ id=\"form\" }} holds 2 inputs, and the text went into {{ id=\"{name}\" }}: \
                     name that one to fill it"
                ),
                "{platform:?} {i}"
            );
        }
    }
}

#[tokio::test]
async fn an_input_without_an_identifier_is_told_by_its_place_and_never_guessed() {
    let unseen = format!(
        "{{ id=\"form\" }} holds 2 inputs, {{ role=textField }} and {{ role=textField }}, and smix \
         did not see which field took the text: {NO_NAME}"
    );
    for platform in BOTH {
        // the container's centre, and so the tap, is in the second row
        let mut rows = two_plain();
        rows[1].bounds.y = 210.0;
        let at = |y: i32| held_by("", json!([40, y, 300, 40]));
        assert_eq!(
            warning(platform, rows.clone(), at(210)).await,
            "{ id=\"form\" } holds 2 inputs, and the text went into { role=textField } at \
             (40, 210, 300, 40), which has no name of its own: give it an identifier and name that",
            "{platform:?}"
        );
        // the first row's place while the tap was on the second: something moved
        for focused in [at(100), at(150), held_by("email", frame(0)), None] {
            let said = warning(platform, rows.clone(), focused.clone()).await;
            assert_eq!(said, unseen, "{platform:?} {focused:?}");
        }
    }
}

/// A native drop-down that can be typed into is not listed: what the runner
/// says of it is still an answer.
#[tokio::test]
async fn a_field_that_is_not_listed_is_named_when_the_runner_names_it() {
    for platform in BOTH {
        let rows = || {
            let mut city = row(1, Role::Picker, Some("city"));
            city.raw_type = "android.widget.AutoCompleteTextView".into();
            city.role = Some(Role::Button);
            vec![
                row(0, Role::TextField, Some("email")),
                city,
                row(2, Role::TextField, Some("name")),
            ]
        };
        let listed = "{ id=\"form\" } holds 2 inputs, { id=\"email\" } and { id=\"name\" }";
        assert_eq!(
            warning(platform, rows(), held_by("city", frame(1))).await,
            format!(
                "{listed}, and the text went into {{ id=\"city\" }}, which is none of them: name \
                 the one you mean"
            ),
            "{platform:?}"
        );
        // no element of the tree has the first, and the second is no name
        for unknown in ["town", ""] {
            assert_eq!(
                warning(platform, rows(), held_by(unknown, frame(1))).await,
                format!("{listed}, and smix did not see which field took the text: {NAME_ONE}"),
                "{platform:?} {unknown}"
            );
        }
    }
}

/// An identifier two elements outside the list share names neither.
#[tokio::test]
async fn an_unlisted_identifier_two_elements_share_is_not_said() {
    for platform in BOTH {
        let mut rows = native_and_compose();
        for i in [2, 3] {
            let mut cell = row(i, Role::Button, Some("cell"));
            cell.raw_type = "android.widget.AutoCompleteTextView".into();
            rows.push(cell);
        }
        let said = warning(platform, rows, held_by("cell", frame(2))).await;
        assert!(
            said.contains("did not see which field"),
            "{platform:?}: {said}"
        );
    }
}

#[tokio::test]
async fn one_input_is_no_warning_and_no_list() {
    for platform in BOTH {
        let one = || vec![row(0, Role::TextField, Some("email"))];
        let said = warning(platform, one(), held_by("email", frame(0))).await;
        assert_eq!(said, "", "{platform:?}");
        let e = fill(platform, one(), ok(refused(false)), false)
            .await
            .expect_err("refused");
        assert!(e.message.ends_with("Nothing was typed"), "{}", e.message);
    }
}

#[tokio::test]
async fn a_secret_shows_no_words_of_the_screen() {
    for platform in BOTH {
        let mut rows = two_plain();
        rows[0].label = Some("zq-label".into());
        rows[1].placeholder_value = Some("zq-hint".into());
        for (secret, words) in [
            (false, "{ label=\"zq-label\" } and { text=\"zq-hint\" }"),
            (true, "{ role=textField } and { role=textField }"),
        ] {
            let e = fill(platform, rows.clone(), ok(refused(false)), secret)
                .await
                .expect_err("refused");
            assert!(e.message.contains(words), "{platform:?}: {}", e.message);
            let read = fill(platform, rows.clone(), landed(None), secret)
                .await
                .expect("the text went in");
            let said = read.warning().unwrap_or_default();
            assert!(said.contains(words), "{platform:?}: {said}");
            for said in [e.message.as_str(), said] {
                assert_eq!(said.contains("zq-"), !secret, "{platform:?}: {said}");
            }
        }
    }
}

#[tokio::test]
async fn an_identifier_two_inputs_share_does_not_tell_which() {
    let mut rows = vec![
        row(0, Role::TextField, Some("cell")),
        row(1, Role::TextField, Some("cell")),
    ];
    rows[1].bounds.y = 210.0;
    for platform in BOTH {
        let at = |y: i32| held_by("cell", json!([40, y, 300, 40]));
        let told = warning(platform, rows.clone(), at(210)).await;
        assert!(
            told.contains("went into { id=\"cell\" } at (40, 210, 300, 40), which has no name"),
            "{platform:?}: {told}"
        );
        let moved = warning(platform, rows.clone(), at(100)).await;
        assert!(
            moved.contains("did not see which field"),
            "{platform:?}: {moved}"
        );
    }
}

/// What a drop-down's field holds is typed text, whatever its role.
#[tokio::test]
async fn the_text_an_input_holds_is_not_its_name() {
    for platform in BOTH {
        let mut rows = native_and_compose();
        rows[1].identifier = None;
        rows[1].text = Some("zq-typed".into());
        let e = fill(platform, rows, ok(refused(false)), false)
            .await
            .expect_err("refused");
        assert!(
            !e.message.contains("zq-typed"),
            "{platform:?}: {}",
            e.message
        );
        assert!(e.message.contains("holds 2 inputs"), "{}", e.message);
    }
}
