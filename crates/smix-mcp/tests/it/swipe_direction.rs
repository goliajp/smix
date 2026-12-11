//! `smix_swipe` and `smix_scroll` take the same four words and mean
//! different things by them; what the server advertises has to say which.
//!
//! Asked of the server itself over stdio, as an MCP client reads it.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// (tool description, its `direction` argument's description).
fn advertised(tool: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_smix-mcp"))
        // nothing listens on port 1 and the only adb fails: no adb server
        // of the machine is asked, and none is started
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env_remove("ANDROID_SDK_ROOT")
        .env("SMIX_RUNNER_PORT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("smix-mcp spawns");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    let mut next = || {
        let mut line = String::new();
        stdout.read_line(&mut line).expect("read");
        serde_json::from_str::<serde_json::Value>(&line)
            .unwrap_or_else(|e| panic!("not JSON-RPC: {line:?} ({e})"))
    };
    let init = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}});
    writeln!(stdin, "{init}").expect("write");
    assert_eq!(next()["id"], 1);
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .expect("write");
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).expect("write");
    let listed = next();
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    let tools = listed["result"]["tools"].as_array().expect("a tool list");
    let found: Vec<_> = tools.iter().filter(|t| t["name"] == tool).collect();
    assert_eq!(found.len(), 1, "exactly one tool named {tool}");
    let text = |v: &serde_json::Value| v.as_str().expect("a description").to_string();
    (
        text(&found[0]["description"]),
        text(&found[0]["inputSchema"]["properties"]["direction"]["description"]),
    )
}

#[test]
fn smix_swipe_says_its_direction_is_the_fingers() {
    let (tool, argument) = advertised("smix_swipe");
    for (which, said) in [("tool", &tool), ("direction argument", &argument)] {
        assert!(
            said.contains("finger"),
            "smix_swipe's {which} description does not say the direction is the way \
             the finger moves: {said}"
        );
        let old = said.to_lowercase();
        assert!(
            !old.contains("want to see") && !old.contains("not which way the finger"),
            "smix_swipe's {which} description still gives the direction the meaning \
             smix_scroll has: {said}"
        );
    }
}

#[test]
fn smix_scroll_still_says_its_direction_is_where_to_look() {
    let (_, argument) = advertised("smix_scroll");
    assert!(
        argument.to_lowercase().contains("want to see"),
        "smix_scroll's direction names what to bring into view, and its description \
         has to keep saying so: {argument}"
    );
}

/// What the tool sends for a direction is the core function's path for
/// that word — the one the command line and a flow send.
#[test]
fn a_direction_becomes_the_fingers_path() {
    let mut checked = 0;
    for direction in smix_input::SwipeDirection::ALL {
        for word in [
            direction.as_str().to_string(),
            direction.as_str().to_uppercase(),
        ] {
            assert_eq!(
                smix_mcp::swipe_path(Some(&word), None, None),
                Ok(direction.finger_path()),
                "smix_swipe {{ direction: {word} }}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 8, "four directions, each in both cases");
}

#[test]
fn a_pair_of_points_is_sent_as_given_and_never_alongside_a_direction() {
    assert_eq!(
        smix_mcp::swipe_path(None, Some("50%,80%"), Some("0.5,0.2")),
        Ok(((0.5, 0.8), (0.5, 0.2)))
    );
    for (direction, from, to) in [
        (None, None, None),
        (None, Some("50%,80%"), None),
        (Some("up"), Some("50%,80%"), Some("50%,20%")),
        (Some("sideways"), None, None),
    ] {
        assert!(
            smix_mcp::swipe_path(direction, from, to).is_err(),
            "{direction:?} {from:?} {to:?} is not one swipe"
        );
    }
}
