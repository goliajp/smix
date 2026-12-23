//! `smix_clear_app_data` on an Android device whose adb does what it is asked.
//! Nothing reads the app's data there, so the tool does not say it is cleared,
//! and the tools after it are about the app that was started.

use super::a_fill_that_reads_other_text_is_an_error::tool;
use super::an_android_device_of_another_session_is_not_taken::{OURS, adb, machine, serve};
use super::server::Server;
use serde_json::json;
use std::collections::BTreeSet;

const FIRST: &str = "com.example.first";
const CLEARED: &str = "com.example.cleared";

#[test]
fn the_app_cleared_is_the_one_driven_next_and_is_not_said_to_be_cleared() {
    let (port, asked, machine, _leases) = machine(env!("CARGO_PKG_VERSION"));
    adb(machine.path(), &format!("{OURS} tcp:{port} tcp:28080\n"));
    let mut server = serve(machine.path(), Some(OURS), port);
    let (reply, _) = tool(
        &mut server,
        2,
        "smix_launch_app",
        json!({"bundleId": FIRST}),
    );
    assert!(reply["result"].is_object(), "{reply}");
    // the apps the requests of one read of the screen name; /health names none
    let names = |server: &mut Server, id| {
        let before = asked.bundles().len();
        tool(server, id, "smix_tree", json!({}));
        let named = asked.bundles().split_off(before);
        named.into_iter().flatten().collect::<BTreeSet<_>>()
    };
    assert_eq!(names(&mut server, 3), [FIRST.to_string()].into());

    let clear = json!({"bundleId": CLEARED});
    let (reply, _) = tool(&mut server, 4, "smix_clear_app_data", clear);
    let result = &reply["result"];
    assert_eq!(result["structuredContent"]["ok"], true, "{reply}");
    assert_eq!(result["structuredContent"]["verified"], false, "{reply}");
    let why = result["structuredContent"]["why"].as_str();
    assert_eq!(why, Some(smix_mcp::read_back::APP_DATA), "{reply}");
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    assert!(
        text.starts_with(&format!("asked the device to clear the data of {CLEARED}")),
        "{text}"
    );
    let adb = std::fs::read_to_string(machine.path().join("asked")).expect("the record");
    let clear = adb.find(&format!("pm clear {CLEARED}"));
    let start = adb.rfind(&format!("{CLEARED}/.Main"));
    assert!(clear.is_some() && clear < start, "{adb}");
    assert_eq!(names(&mut server, 5), [CLEARED.to_string()].into());
}
