//! A tool whose read is made again until it has an answer says how long it
//! looked, as `lookedMs`, whichever way the looking ended; a read made
//! once says no time.

use std::cell::Cell;
use std::time::Duration;

use smix_mcp::read_again::after_a_stop;
use smix_mcp::read_back::ReadBack;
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

fn looked_ms(fields: &serde_json::Value) -> Duration {
    let ms = fields["lookedMs"]
        .as_u64()
        .unwrap_or_else(|| panic!("no lookedMs: {fields}"));
    Duration::from_millis(ms)
}

#[tokio::test]
async fn a_stop_read_again_says_how_long_it_took() {
    let looks = Cell::new(0);
    let read = after_a_stop(counted(&looks, |n| Ok(n < 2)))
        .await
        .expect("the list reads");
    assert_eq!(looks.get(), 2);
    let fields = ReadBack::of_stopped_app("com.example.app", Ok((read.read, read.previous)))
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

#[test]
fn the_tool_that_stops_says_how_long_it_looked() {
    let tools = super::tool_bodies::tools();
    assert_eq!(
        tools["smix_stop_app"].matches(".looked(took)").count(),
        1,
        "a stop carries the time of its read"
    );
}
