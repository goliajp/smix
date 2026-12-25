//! `authoring propose` that fails says whose failure it is: the flow file the
//! caller named and what stands in it are the caller's, the local `claude`
//! and the edits it proposes are the host's.

use super::an_authoring_failure_says_whose_it_is::{
    Row, With, at, not_there, not_written, nowhere, words, write, wrong,
};
use std::path::Path;

const NOT_A_FLOW: &str = ": : not a flow\n- [";
/// A flow whose step the parser takes and maestro yaml has no spelling for.
const NOT_WRITTEN_BACK: &str = "appId: smix.authoring.test\n---\n- tapOn: {id: go, index: 1}\n";
const FLOW: &str = "appId: smix.authoring.test\n---\n- tapOn: go\n";

fn propose(dir: &Path, flow: &str, output: &str) -> Vec<String> {
    let bundle = at(dir, "bundle");
    words(&["propose", flow, "--bundle-dir", &bundle, "--output", output])
}

const ROWS: [Row; 7] = [
    Row {
        name: "propose: a flow that is not there",
        arrange: |dir| propose(dir, &at(dir, "no-flow.yaml"), &at(dir, "out")),
        with: With::None,
        cause: "flow",
        says: |dir| {
            format!(
                "propose: ReadFlow({:?})",
                not_there(&at(dir, "no-flow.yaml"))
            )
        },
    },
    Row {
        name: "propose: a file that is not a flow",
        arrange: |dir| {
            let flow = write(dir, "flow.yaml", NOT_A_FLOW);
            propose(dir, &flow, &at(dir, "out"))
        },
        with: With::None,
        cause: "flow",
        says: |_| {
            let e = smix_adapter_maestro::parse_flow_yaml(NOT_A_FLOW).expect_err("not a flow");
            format!("propose: ParseFlow({:?})", e.to_string())
        },
    },
    Row {
        name: "propose: no claude on this machine",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &at(dir, "out")),
        with: With::NoClaude,
        cause: "host",
        says: |dir| {
            let words = not_there(&at(dir, "no-such-file"));
            let version = env!("CARGO_PKG_VERSION");
            format!(
                "propose: Propose(ExpectationFailure {{ ok: False(false), cause: Host, code: \
                 DriverError, message: \"ai-tier: could not run the claude CLI at `claude`: \
                 {words}\", selector: None, suggestions: [], visible_elements: [], hint: \
                 Some(\"install the claude CLI, or point claude_bin at it (currently `claude`)\"), \
                 smix_version: \"{version}\", screenshot: None, device_log: [], visible_total: \
                 None, windows: [], unreadable_windows: None, no_runner_answered: false, \
                 runner_hung_up: false, typed: None, typed_verb: None, focus: None, \
                 advice_beside_key_events: None, unread_looks: None, read: None, untouched: None }})"
            )
        },
    },
    Row {
        name: "propose: an edit of a step the flow does not have",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &at(dir, "out")),
        with: With::ClaudeSays(r#"{"edits":[{"op":"reorderStep","from_index":9,"to_index":0}]}"#),
        cause: "host",
        says: |_| "propose: Apply(Invalid(IndexOutOfRange { index: 9, flow_len: 1 }))".into(),
    },
    Row {
        name: "propose: an amended flow that cannot be written",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &nowhere(dir)),
        with: With::ClaudeSays(r#"{"edits":[]}"#),
        cause: "host",
        says: not_written,
    },
    Row {
        name: "propose: a step the caller wrote that maestro yaml cannot write back",
        arrange: |dir| {
            let flow = write(dir, "flow.yaml", NOT_WRITTEN_BACK);
            propose(dir, &flow, &at(dir, "out"))
        },
        with: With::ClaudeSays(r#"{"edits":[]}"#),
        cause: "flow",
        says: |_| r#"propose: Emit(Unsupported { verb: "selector-modifiers" })"#.into(),
    },
    Row {
        name: "propose: a selector the local claude proposed that maestro yaml cannot write",
        arrange: |dir| propose(dir, &write(dir, "flow.yaml", FLOW), &at(dir, "out")),
        with: With::ClaudeSays(
            r#"{"edits":[{"op":"replaceSelector","step_index":0,"new_selector":{"focused":true}}]}"#,
        ),
        cause: "host",
        says: |_| r#"propose: Emit(Unsupported { verb: "focused" })"#.into(),
    },
];

#[test]
fn a_propose_that_fails_says_whose_failure_it_is() {
    let (driven, wrong) = wrong(&ROWS);
    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 7);
}
