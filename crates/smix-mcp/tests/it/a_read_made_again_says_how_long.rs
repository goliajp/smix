//! A tool whose read is made again until it has an answer says how long it
//! looked, as `lookedMs`, whichever way the looking ended; a read made
//! once says no time.

use std::time::Duration;

use smix_mcp::read_back::ReadBack;

#[test]
fn a_read_made_again_says_how_long_it_took() {
    let took = Duration::from_millis(250);
    let fields = ReadBack::from_verdict(Ok(())).looked(Some(took)).fields();
    assert_eq!(fields["verified"], true, "{fields}");
    assert_eq!(fields["lookedMs"], 250, "{fields}");
}

#[test]
fn a_read_made_once_says_no_time() {
    let fields = ReadBack::of_key(None).fields();
    assert_eq!(fields["verified"], false, "{fields}");
    assert!(fields.get("lookedMs").is_none(), "{fields}");
}

#[test]
fn the_tools_that_launch_and_stop_say_how_long_they_looked() {
    let tools = super::tool_bodies::tools();
    assert_eq!(
        tools["smix_stop_app"]
            .matches(".looked(Some(stopped.took))")
            .count(),
        1,
        "a stop carries the time of its read"
    );
    assert_eq!(
        tools["smix_launch_app"]
            .matches(".looked(Some(launched.read.took))")
            .count(),
        1,
        "a launch carries the time of its read"
    );
}
