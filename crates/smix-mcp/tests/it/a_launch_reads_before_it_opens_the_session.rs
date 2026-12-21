//! `smix_launch_app` launches and reads the launch in one call of the SDK,
//! and only then opens the runner session, without bringing the app to the
//! front again: a session opened first, or one that activates the app,
//! would show the next tool a screen the read did not see.

use super::a_fill_that_reads_other_text_is_an_error::{BUNDLE, UDID, error, tool, unlaunched};
use super::one_launch_read::{said_by, said_for_no_process};
use serde_json::json;

#[test]
fn the_launch_is_read_before_the_session_opens_and_the_session_does_not_activate() {
    let (mut server, asked, _machine) = unlaunched(vec![], true, true);
    let (reply, _) = tool(
        &mut server,
        2,
        "smix_launch_app",
        json!({"bundleId": BUNDLE}),
    );
    drop(server);
    assert_eq!(
        reply["result"]["structuredContent"]["verified"], true,
        "{reply}"
    );
    let log = asked.lock().expect("runner requests");
    let at = |path: &str| {
        let found: Vec<usize> = log
            .iter()
            .enumerate()
            .filter(|(_, (p, _))| p == path)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            found.len(),
            1,
            "{path} asked {} times: {log:?}",
            found.len()
        );
        found[0]
    };
    let (read, opened) = (at("/app/launched"), at("/session/open"));
    assert!(read < opened, "the session opened before the read: {log:?}");
    let body = &log[opened].1;
    assert_eq!(body["activate"], false, "{body}");
    assert_eq!(body["bundleId"], BUNDLE, "{body}");
}

#[test]
fn a_launch_says_what_the_sdk_read_as_sim_launch_does() {
    let (mut server, _asked, _machine) = unlaunched(vec![], true, false);
    let (reply, _) = tool(
        &mut server,
        2,
        "smix_launch_app",
        json!({"bundleId": BUNDLE}),
    );
    drop(server);
    let data = &error(&reply)["data"];
    assert_eq!(data["readOutcome"], "differs", "{reply}");
    assert_eq!(said_by(data), said_for_no_process(UDID, BUNDLE), "{reply}");
}
