//! A stopped app's process and the text of a field an app keeps the
//! value of are read again: the first look after the call reads the state
//! on its way out.

use std::cell::Cell;
use std::time::Instant;

use smix_mcp::read_again::{after_a_fill, after_a_stop};
use smix_mcp::read_back::{FieldRead, ReadBack};
use smix_sdk::looked::{BOUND, Ended, Looked, for_the_bound};

/// What a field reads at the look of that number.
type Read = Box<dyn Fn(u32) -> Result<FieldRead, String>>;

const APP: &str = "com.example.app";

fn field(value: &str) -> Result<FieldRead, String> {
    Ok(FieldRead {
        value: Some(value.into()),
        placeholder: Some("Email".into()),
    })
}

/// What was read last, without how long the looking took.
fn kept<T>(read: Result<Looked<T>, String>) -> Result<T, String> {
    read.map(|read| read.read)
}

/// `read(n)` as the answer to the n-th look, counted in `looks`.
fn counted<T>(
    looks: &Cell<u32>,
    read: impl Fn(u32) -> Result<T, String>,
) -> impl FnMut() -> std::future::Ready<Result<T, String>> {
    move || {
        looks.set(looks.get() + 1);
        std::future::ready(read(looks.get()))
    }
}

#[tokio::test]
async fn an_app_still_listed_at_the_first_look_is_looked_for_again() {
    let looks = Cell::new(0);
    let read = after_a_stop(counted(&looks, |n| Ok(n < 2))).await;
    assert_eq!(looks.get(), 2, "looks after the stop");
    assert!(ReadBack::of_app(APP, false, kept(read)).is_verified());
}

#[tokio::test]
async fn an_app_that_never_leaves_is_said_with_how_long_it_was_looked_for() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_stop(counted(&looks, |_| Ok(true))).await;
    let took = began.elapsed();
    assert!(looks.get() > 1, "{} looks", looks.get());
    assert!(took >= BOUND, "returned after {took:?} for {BOUND:?}");
    let back = ReadBack::of_app(APP, false, kept(read));
    let said = for_the_bound(format_args!(
        "{APP} is still among the simulator's running apps"
    ));
    assert_eq!(back.why(), Some(said.as_str()));
}

#[tokio::test]
async fn a_list_that_cannot_be_read_is_not_read_again() {
    let looks = Cell::new(0);
    let read = after_a_stop(counted(&looks, |_| Err("no such device".into()))).await;
    assert_eq!(looks.get(), 1);
    assert_eq!(read, Err("no such device".to_string()));
}

#[tokio::test]
async fn a_field_that_takes_the_text_a_moment_later_is_read_again() {
    let looks = Cell::new(0);
    let arriving = |n| field(if n < 3 { "ad" } else { "ada" });
    let read = after_a_fill("ada", counted(&looks, arriving)).await;
    // the two on its way, and the text typed at two looks in a row
    assert_eq!(looks.get(), 4, "looks after the fill");
    assert!(ReadBack::of_fill("ada", kept(read)).is_verified());

    // the placeholder is an empty field: text may still be on its way in
    let looks = Cell::new(0);
    let arriving = |n| field(if n < 2 { "Email" } else { "ada" });
    let read = after_a_fill("ada", counted(&looks, arriving)).await;
    assert_eq!(looks.get(), 3, "looks after the fill");
    assert!(ReadBack::of_fill("ada", kept(read)).is_verified());
}

/// An app that keeps the field's value itself can write its old value
/// back after the first look has read the text typed.
#[tokio::test]
async fn the_text_typed_read_once_and_then_other_text_is_not_verified() {
    let looks = Cell::new(0);
    let written_back = |n| field(if n == 1 { "ada" } else { "ADA" });
    let read = after_a_fill("ada", counted(&looks, written_back)).await;
    assert_eq!(looks.get(), 3, "the text typed once, the other text twice");
    assert_eq!(read.as_ref().map(|read| read.read.1), Ok(Ended::Settled));
    assert_eq!(
        ReadBack::of_fill("ada", kept(read)).why(),
        Some(
            "the field reads back 3 characters that are not the ones typed and read the same \
             at two looks in a row"
        )
    );
}

#[tokio::test]
async fn the_text_typed_is_the_answer_at_the_second_look_in_a_row_that_reads_it() {
    let looks = Cell::new(0);
    let read = after_a_fill("ada", counted(&looks, |_| field("ada"))).await;
    assert_eq!(looks.get(), 2, "looks at a field that kept the text");
    assert_eq!(read.as_ref().map(|read| read.read.1), Ok(Ended::Answered));
    assert!(ReadBack::of_fill("ada", kept(read)).is_verified());

    // nothing typed into a field that goes on showing its placeholder
    let looks = Cell::new(0);
    let read = after_a_fill("", counted(&looks, |_| field("Email"))).await;
    assert_eq!(looks.get(), 2, "looks at a field that stayed empty");
    assert!(ReadBack::of_fill("", kept(read)).is_verified());
}

/// The start of the text is text still arriving, so it is looked at for
/// the bound though every look reads the same.
#[tokio::test]
async fn a_field_that_never_takes_the_text_is_said_with_how_long_it_was_looked_for() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_fill("ada", counted(&looks, |_| field("ad"))).await;
    assert!(began.elapsed() >= BOUND);
    assert!(looks.get() > 2, "{} looks", looks.get());
    assert_eq!(read.as_ref().map(|read| read.read.1), Ok(Ended::Bound));
    let said = for_the_bound("the field reads back 2 characters where 3 were typed");
    assert_eq!(
        ReadBack::of_fill("ada", kept(read)).why(),
        Some(said.as_str())
    );
}

#[tokio::test]
async fn other_text_read_the_same_at_two_looks_is_the_answer_at_the_second() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_fill("ada", counted(&looks, |_| field("ADA"))).await;
    let took = began.elapsed();
    assert_eq!(looks.get(), 2, "looks at a field that had settled");
    assert!(took < BOUND / 3, "returned after {took:?} for {BOUND:?}");
    assert_eq!(
        ReadBack::of_fill("ada", kept(read)).why(),
        Some(
            "the field reads back 3 characters that are not the ones typed and read the same \
             at two looks in a row"
        )
    );
}

#[tokio::test]
async fn text_that_changes_at_every_look_is_looked_at_for_the_bound() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let changing = |n| field(&format!("x{n}"));
    let read = after_a_fill("ada", counted(&looks, changing)).await;
    assert!(began.elapsed() >= BOUND);
    assert!(looks.get() > 2, "{} looks", looks.get());
    let last = format!("x{}", looks.get()).chars().count();
    let said = for_the_bound(format_args!(
        "the field reads back {last} characters that are not the ones typed"
    ));
    let said_longer = for_the_bound(format_args!(
        "the field reads back {last} characters where 3 were typed"
    ));
    let back = ReadBack::of_fill("ada", kept(read));
    let why = back.why().expect("a reason");
    assert!(why == said || why == said_longer, "{why}");
}

#[tokio::test]
async fn a_field_more_looks_cannot_read_is_answered_at_the_first() {
    let masked = || field("\u{2022}\u{2022}\u{2022}");
    let unreadable: [(&str, Read); 3] = [
        ("masked", Box::new(move |_| masked())),
        (
            "no value",
            Box::new(|_| {
                Ok(FieldRead {
                    value: None,
                    placeholder: None,
                })
            }),
        ),
        ("gone", Box::new(|_| Err("gone".into()))),
    ];
    let mut walked = 0;
    for (which, read) in unreadable {
        let looks = Cell::new(0);
        let _ = after_a_fill("ada", counted(&looks, read)).await;
        assert_eq!(looks.get(), 1, "{which}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}

/// The tools need a simulator to be called, so that each makes its read
/// through the one that reads again is read from their source.
#[test]
fn the_tools_that_stop_and_fill_read_through_these() {
    let tools = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/act_tools.rs");
    let tools = std::fs::read_to_string(tools).expect("the tools' source");
    let mut walked = 0;
    for read in ["read_again::after_a_stop(", "read_again::after_a_fill("] {
        assert_eq!(tools.matches(read).count(), 1, "calls of {read}");
        walked += 1;
    }
    assert_eq!(walked, 2);
    // the launch reads the list once: its tool answers with the app's pid
    assert_eq!(tools.matches("= running(").count(), 1, "single looks");
}
