//! A stopped app can still be listed at the first read after it stops: the
//! stop is read again until the bound by the SDK's stop read, which the
//! tool calls, and the server keeps no poll of its own.

#[test]
fn the_tool_that_stops_reads_through_this() {
    let tools = super::tool_bodies::tools();
    assert_eq!(tools["smix_stop_app"].matches("stop_and_read(").count(), 1);
    assert_eq!(
        tools["smix_launch_app"].matches("launch_and_read(").count(),
        1
    );
    assert_eq!(tools["smix_fill"].matches("ReadBack::of_typed(").count(), 1);
    assert_eq!(tools["smix_fill"].matches("after_a_fill(").count(), 0);

    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let src = super::source_tree::files(&src_dir, "rs");
    let source = |file: &str| std::fs::read_to_string(src_dir.join(file)).expect("MCP source");
    assert!(!src_dir.join("read_again.rs").exists());
    assert_eq!(
        source("read_back.rs").matches("LAST_READS.into()").count(),
        1
    );
    assert_eq!(source("act_tools.rs").matches("lastReads").count(), 0);
    let mut checked = 0;
    for obsolete in [
        "after_a_fill",
        "of_fill",
        "after_a_stop",
        "of_launched_app",
        "of_stopped_app",
        "read_again",
    ] {
        let calls: usize = src
            .iter()
            .map(|(_, text)| text.matches(obsolete).count())
            .sum();
        assert_eq!(calls, 0, "{obsolete} in the host");
        checked += 1;
    }
    assert_eq!(checked, 6);
}
