//! A stopped app can still be listed at the first read after it stops.

use std::cell::Cell;
use std::time::Instant;

use smix_mcp::read_again::after_a_stop;
use smix_mcp::read_back::ReadBack;
use smix_runner_wire::ReadOutcome;
use smix_sdk::looked::{BOUND, for_the_bound, last_two};

const APP: &str = "com.example.app";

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
    assert!(ReadBack::of_stopped_app(APP, last_two(read).0).is_verified());
}

#[tokio::test]
async fn a_stopped_app_still_listed_reads_the_same_at_its_last_two_looks() {
    let looks = Cell::new(0);
    let began = Instant::now();
    let read = after_a_stop(counted(&looks, |_| Ok(true))).await;
    let took = began.elapsed();
    assert!(looks.get() > 1, "{} looks", looks.get());
    assert!(took >= BOUND, "returned after {took:?} for {BOUND:?}");
    let back = ReadBack::of_stopped_app(APP, last_two(read).0);
    let said = for_the_bound(format_args!(
        "{APP} is still among the simulator's running apps"
    ));
    assert_eq!(back.why(), Some(said.as_str()));
    assert_eq!(back.read_outcome(), ReadOutcome::Differs);
    let once = ReadBack::of_stopped_app(APP, Ok((true, None)));
    assert_eq!(once.read_outcome(), ReadOutcome::Unread, "{once:?}");
}

#[tokio::test]
async fn a_list_that_cannot_be_read_is_not_read_again() {
    let looks = Cell::new(0);
    let read = after_a_stop(counted(&looks, |_| Err("no such device".into()))).await;
    assert_eq!(looks.get(), 1);
    assert_eq!(read, Err("no such device".to_string()));
}

#[test]
fn the_tool_that_stops_reads_through_this() {
    let tools = super::tool_bodies::tools();
    assert_eq!(tools["smix_stop_app"].matches("after_a_stop(").count(), 1);
    assert_eq!(tools["smix_fill"].matches("ReadBack::of_typed(").count(), 1);
    assert_eq!(tools["smix_fill"].matches("after_a_fill(").count(), 0);
    assert_eq!(tools["smix_launch_app"].matches("= running(").count(), 1);

    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = super::source_tree::files(&src_dir, "rs");
    let source = |file: &str| std::fs::read_to_string(src_dir.join(file)).expect("MCP source");
    let again = source("read_again.rs");
    assert_eq!(again.matches("fn after_a_stop").count(), 1);
    assert_eq!(
        source("read_back.rs").matches("LAST_READS.into()").count(),
        1
    );
    assert_eq!(source("act_tools.rs").matches("lastReads").count(), 0);
    for obsolete in ["after_a_fill", "of_fill"] {
        let calls: usize = src
            .iter()
            .map(|(_, text)| text.matches(obsolete).count())
            .sum();
        assert_eq!(calls, 0, "{obsolete} in the host");
    }
}
