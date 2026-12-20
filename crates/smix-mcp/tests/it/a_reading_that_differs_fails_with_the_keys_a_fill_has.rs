//! A change whose reading differs from what was asked answers with a
//! JSON-RPC error, and its `data` names the reading with the keys a fill
//! that read other text has: `ok`, `cause`, `readOutcome`, `verb`, `read`.

use super::a_fill_that_reads_other_text_is_an_error::{
    BUNDLE, HELD, differs, error, filled, message, tool, unlaunched,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const COMMON: [&str; 5] = ["ok", "cause", "readOutcome", "verb", "read"];

fn keys(data: &Value) -> BTreeSet<&str> {
    data.as_object()
        .unwrap_or_else(|| panic!("no data object: {data}"))
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn a_launch_the_simulator_does_not_list_is_an_error_named_like_a_fill_s() {
    let (mut server, _asked, _machine) = unlaunched(vec![], true, false);
    let (reply, _) = tool(
        &mut server,
        2,
        "smix_launch_app",
        json!({"bundleId": BUNDLE}),
    );
    drop(server);
    let launched = error(&reply);
    assert!(
        message(launched).contains("is not among the simulator's running apps"),
        "{reply}"
    );
    let launch = &launched["data"];
    assert_eq!(launch["ok"], false, "{reply}");
    assert_eq!(launch["cause"], "app", "{reply}");
    assert_eq!(launch["readOutcome"], "differs", "{reply}");
    assert_eq!(launch["verb"], "smix_launch_app", "{reply}");
    assert_eq!(launch["read"], false, "{reply}");
    assert!(
        launch["why"]
            .as_str()
            .is_some_and(|why| why.contains(BUNDLE)),
        "{reply}"
    );

    let (reply, ..) = filled(differs(HELD, false), json!({}), true);
    let fill = &error(&reply)["data"];
    assert_eq!(fill["readOutcome"], "differs", "{reply}");
    let shared: BTreeSet<&str> = keys(launch).intersection(&keys(fill)).copied().collect();
    assert_eq!(
        shared,
        BTreeSet::from(COMMON),
        "a failing launch and a failing fill name their reading differently"
    );
}
