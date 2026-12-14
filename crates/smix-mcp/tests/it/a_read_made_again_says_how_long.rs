//! A tool whose read is made again until it has an answer says how long it
//! looked, as `lookedMs`, whichever way the looking ended; a read made
//! once says no time.

use std::cell::Cell;
use std::time::{Duration, Instant};

use smix_mcp::read_again::{after_a_fill, after_a_stop};
use smix_mcp::read_back::{FieldRead, ReadBack};
use smix_sdk::looked::{BOUND, Ended};

fn field(value: &str) -> Result<FieldRead, String> {
    Ok(FieldRead {
        value: Some(value.into()),
        placeholder: None,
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

/// The fill's fields after `value` was read at every look, with how the
/// looking ended and how long the call took.
async fn filled(value: &'static str) -> (serde_json::Value, Ended, Duration) {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_fill("ada", counted(&looks, |_| field(value)))
        .await
        .expect("the field reads");
    let took = began.elapsed();
    let (field, ended) = read.read;
    let back = ReadBack::of_fill("ada", Ok((field, ended))).looked(Some(read.took));
    (back.fields(), ended, took)
}

fn looked_ms(fields: &serde_json::Value) -> Duration {
    let ms = fields["lookedMs"]
        .as_u64()
        .unwrap_or_else(|| panic!("no lookedMs: {fields}"));
    Duration::from_millis(ms)
}

#[tokio::test]
async fn each_way_a_fill_is_looked_at_says_how_long_it_took() {
    let (answered, ended, took) = filled("ada").await;
    assert_eq!(ended, Ended::Answered);
    assert_eq!(answered["verified"], true, "{answered}");
    assert!(looked_ms(&answered) <= took, "{answered} in {took:?}");

    let (settled, ended, took) = filled("ADA").await;
    assert_eq!(ended, Ended::Settled);
    assert_eq!(settled["verified"], false, "{settled}");
    assert!(looked_ms(&settled) <= took, "{settled} in {took:?}");

    let (bound, ended, took) = filled("ad").await;
    assert_eq!(ended, Ended::Bound);
    let looked = looked_ms(&bound);
    assert!(looked >= BOUND && looked <= took, "{bound} in {took:?}");
    assert!(
        bound["why"]
            .as_str()
            .is_some_and(|why| why.ends_with("after looking until the 3 s bound")),
        "{bound}"
    );
}

#[tokio::test]
async fn a_stop_read_again_says_how_long_it_took() {
    let looks = Cell::new(0);
    let read = after_a_stop(counted(&looks, |n| Ok(n < 2)))
        .await
        .expect("the list reads");
    assert_eq!(looks.get(), 2);
    let fields = ReadBack::of_app("com.example.app", false, Ok(read.read))
        .looked(Some(read.took))
        .fields();
    assert_eq!(fields["verified"], true, "{fields}");
    let took = u64::try_from(read.took.as_millis()).expect("a short look");
    assert_eq!(looked_ms(&fields), Duration::from_millis(took));
}

#[test]
fn a_read_made_once_says_no_time() {
    let fields = ReadBack::of_key(None).fields();
    assert_eq!(fields["verified"], false, "{fields}");
    assert!(fields.get("lookedMs").is_none(), "{fields}");
}

/// The tools need a simulator to be called, so that each hands on the time
/// of the read it made again is read from their source.
#[test]
fn the_tools_that_stop_and_fill_say_how_long_they_looked() {
    let tools = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/act_tools.rs");
    let tools = std::fs::read_to_string(tools).expect("the tools' source");
    assert_eq!(
        tools.matches(".looked(took)").count(),
        2,
        "results with the time"
    );
}
