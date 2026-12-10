//! A stopped app's process and the text of a field an app keeps the
//! value of are read again: the first look after the call reads the state
//! on its way out.

use std::cell::Cell;
use std::time::Instant;

use smix_mcp::read_again::{after_a_fill, after_a_stop};
use smix_mcp::read_back::{FieldRead, ReadBack};
use smix_sdk::looked::{BOUND, for_the_bound};

const APP: &str = "com.example.app";

fn field(value: &str) -> Result<FieldRead, String> {
    Ok(FieldRead {
        value: Some(value.into()),
        placeholder: Some("Email".into()),
    })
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
    assert!(ReadBack::of_app(APP, false, read).is_verified());
}

#[tokio::test]
async fn an_app_that_never_leaves_is_said_with_how_long_it_was_looked_for() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_stop(counted(&looks, |_| Ok(true))).await;
    let took = began.elapsed();
    assert!(looks.get() > 1, "{} looks", looks.get());
    assert!(took >= BOUND, "returned after {took:?} for {BOUND:?}");
    let back = ReadBack::of_app(APP, false, read);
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
    assert_eq!(looks.get(), 3, "looks after the fill");
    assert!(ReadBack::of_fill("ada", read).is_verified());

    // the placeholder is an empty field: text may still be on its way in
    let looks = Cell::new(0);
    let arriving = |n| field(if n < 2 { "Email" } else { "ada" });
    let read = after_a_fill("ada", counted(&looks, arriving)).await;
    assert_eq!(looks.get(), 2, "looks after the fill");
    assert!(ReadBack::of_fill("ada", read).is_verified());
}

#[tokio::test]
async fn a_field_that_never_takes_the_text_is_said_with_how_long_it_was_looked_for() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_fill("ada", counted(&looks, |_| field("ad"))).await;
    assert!(began.elapsed() >= BOUND);
    assert!(looks.get() > 1, "{} looks", looks.get());
    let said = for_the_bound("the field reads back 2 characters where 3 were typed");
    assert_eq!(ReadBack::of_fill("ada", read).why(), Some(said.as_str()));
}

#[tokio::test]
async fn a_field_more_looks_cannot_read_is_answered_at_the_first() {
    let masked = || field("\u{2022}\u{2022}\u{2022}");
    let unreadable: [(&str, Box<dyn Fn(u32) -> Result<FieldRead, String>>); 4] = [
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
        ("as typed", Box::new(|_| field("ada"))),
    ];
    let mut walked = 0;
    for (which, read) in unreadable {
        let looks = Cell::new(0);
        let _ = after_a_fill("ada", counted(&looks, read)).await;
        assert_eq!(looks.get(), 1, "{which}");
        walked += 1;
    }
    assert_eq!(walked, 4);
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
