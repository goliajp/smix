//! A tool description that states how long an element is looked for states
//! the number `TargetLook::USUAL_MS` holds, and the tools that state it are
//! exactly the listed ones. Read from what `tools/list` advertises, so a
//! new description with the number is checked here or it is red, and one
//! written as a literal goes red the day the table changes.

use super::documented_tools_exist::Server;
use smix_sdk::TargetLook;

/// Whether `text` states `n` on its own: not as part of a longer number.
fn states(text: &str, n: &str) -> bool {
    text.match_indices(n).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + n.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_digit() || c == '.')
            && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

fn advertised() -> Vec<(String, String)> {
    let mut server = Server::start();
    let init = server.call(serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "bound-gate", "version": "0" }
        }
    }));
    assert!(init.get("result").is_some(), "no handshake: {init}");
    server.notify(serde_json::json!({
        "jsonrpc": "2.0", "method": "notifications/initialized"
    }));
    let listed = server.call(serde_json::json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/list"
    }));
    listed["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("tools/list returned {listed}"))
        .iter()
        .map(|t| {
            let name = t["name"].as_str().expect("a name").to_string();
            (name, t["description"].as_str().unwrap_or("").to_string())
        })
        .collect()
}

#[test]
fn every_description_that_states_the_bound_reads_it_from_the_table() {
    let tools = advertised();
    let ms = TargetLook::USUAL_MS;
    let secs = ms / 1000;
    // every spelling a description could use for the bound, in seconds or ms
    let spellings = [
        format!("{secs}s"),
        format!("{secs} s"),
        format!("{secs} seconds"),
        format!("{ms}ms"),
        format!("{ms} ms"),
    ];
    let stating: Vec<&str> = tools
        .iter()
        .filter(|(_, d)| spellings.iter().any(|w| states(d, w)))
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(
        stating,
        ["smix_assert_visible"],
        "the tools that state {ms} ms"
    );
    let (_, said) = tools
        .iter()
        .find(|(n, _)| n == "smix_assert_visible")
        .expect("smix_assert_visible is offered");
    let words = format!("waiting up to {secs}s");
    assert!(said.contains(&words), "does not say {words:?}: {said}");
    assert!(tools.len() > 20, "{} tools read", tools.len());
}
