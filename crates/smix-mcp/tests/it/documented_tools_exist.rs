//! Every MCP call the docs print must be a call the server accepts.
//!
//! fact-scan checks that "N tools" equals the number registered — a
//! count, which stays true while every name under it drifts. The names
//! and argument keys are what an agent actually sends, and nothing
//! compared them to the schemas the server advertises.
//!
//! This asks the server itself, over the same stdio transport an MCP
//! client uses: spawn it, handshake, list tools, and check each
//! documented example against the advertised inputSchema. It needs no
//! runner — the server connects lazily, so `tools/list` answers with
//! nothing booted.

use super::server::Server;

const MCP_GUIDE: &str = include_str!("../../../../docs/ai-guide/11-mcp.md");
const MCP_README: &str = include_str!("../../README.md");

/// `smix_tap { "id": "x", "text": "y" }` → ("smix_tap", ["id", "text"]).
/// Only depth-1 keys count: `smix_fill { "target": { "id": … } }` sends
/// `target`, and `id` belongs to the selector nested inside it.
fn documented_calls(doc: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let bytes: Vec<char> = doc.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if !doc[byte_index(&bytes, i)..].starts_with("smix_") {
            i += 1;
            continue;
        }
        let start = byte_index(&bytes, i);
        let name: String = doc[start..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '_')
            .collect();
        let after = &doc[start + name.len()..];
        // The call's argument object must follow on the same line, or
        // this is prose mentioning the tool rather than showing a call.
        let head: String = after.chars().take_while(|c| *c != '\n').collect();
        if !head.trim_start().starts_with('{') {
            i += name.chars().count();
            continue;
        }
        let mut depth = 0usize;
        let mut keys = Vec::new();
        let mut chars = after.char_indices().peekable();
        while let Some((idx, c)) = chars.next() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                '"' if depth == 1 => {
                    let rest = &after[idx + 1..];
                    let key: String = rest.chars().take_while(|c| *c != '"').collect();
                    let post = &rest[key.len()..];
                    if post.starts_with("\":") || post.starts_with("\" :") {
                        keys.push(key.clone());
                    }
                    // Skip past the closing quote so a value is not read
                    // as a key.
                    for _ in 0..key.chars().count() + 1 {
                        chars.next();
                    }
                }
                _ => {}
            }
        }
        out.push((name.clone(), keys));
        i += name.chars().count();
    }
    out
}

fn byte_index(chars: &[char], i: usize) -> usize {
    chars[..i].iter().map(|c| c.len_utf8()).sum()
}

#[test]
fn every_documented_mcp_call_matches_the_advertised_schema() {
    let tools = Server::initialized().listed();

    let mut problems: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (source, doc) in [("11-mcp", MCP_GUIDE), ("smix-mcp/README", MCP_README)] {
        for (name, keys) in documented_calls(doc) {
            let Some(tool) = tools.iter().find(|t| t["name"] == name.as_str()) else {
                problems.push(format!("{source}: no such tool `{name}`"));
                continue;
            };
            let props = tool["inputSchema"]["properties"]
                .as_object()
                .map(|m| m.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            for key in keys {
                checked += 1;
                if !props.contains(&key) {
                    problems.push(format!(
                        "{source}: `{name}` has no argument `{key}` (accepts {props:?})"
                    ));
                }
            }
        }
    }

    assert!(
        checked >= 5,
        "extracted only {checked} argument keys from the MCP docs — the \
         extraction stopped matching and this check would pass by \
         knowing nothing"
    );
    assert!(
        problems.is_empty(),
        "the MCP docs show calls the server would reject:\n  {}",
        problems.join("\n  ")
    );
}

/// The guide's `## Tools` section, up to the next `## ` heading.
fn tools_section(doc: &str) -> &str {
    let start = doc
        .find("\n## Tools\n")
        .expect("11-mcp.md has a `## Tools` section");
    let rest = &doc[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |n| n + 3);
    &rest[..end]
}

/// Every `smix_…` word in a text, in order, repeats kept.
fn tool_words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| w.starts_with("smix_") && w.len() > 5)
        .map(str::to_string)
        .collect()
}

#[test]
fn the_tools_section_lists_every_tool_the_server_offers_once() {
    let tools = Server::initialized().listed();

    let names: Vec<String> = tools
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    assert!(
        !names.is_empty(),
        "tools/list named no tool — this check is reading air"
    );

    // only the first paragraphs of the section: the list itself, before
    // the prose that talks about a few tools again
    let section = tools_section(MCP_GUIDE);
    let list = section
        .split("\n\n")
        .take(2)
        .collect::<Vec<_>>()
        .join("\n\n");
    let words = tool_words(&list);
    let mut problems = Vec::new();
    for name in &names {
        let n = words.iter().filter(|w| *w == name).count();
        if n == 0 {
            problems.push(format!("11-mcp.md Tools misses {name}"));
        } else if n > 1 {
            problems.push(format!(
                "11-mcp.md Tools lists {name} {n} times (want exactly once)"
            ));
        }
    }
    for word in &words {
        if !names.contains(word) {
            problems.push(format!(
                "11-mcp.md Tools lists {word}, which tools/list does not offer"
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_documented_target_lookup_rules_match_the_tool_table() {
    use smix_mcp::timeout::{Row, TABLE};

    let section = tools_section(MCP_GUIDE)
        .split_once("\n### Target lookup with `timeoutMs`\n")
        .expect("11-mcp.md has a target lookup section")
        .1;
    let documented: Vec<_> = section
        .trim_start()
        .lines()
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        documented.len(),
        9,
        "the guide must document nine timeout rules"
    );
    assert_eq!(TABLE.len(), 9, "the code must describe nine timeout rules");

    for (cells, row) in documented.into_iter().zip(TABLE) {
        let (tool, rule, default, instead) = match row {
            Row::Honours(row) => (
                row.tool,
                "Honours",
                format!("{} s", row.usual().as_secs()),
                "—".to_string(),
            ),
            Row::Refuses(row) => (
                row.tool,
                "Refuses",
                "One look".to_string(),
                format!("`{}`", row.instead.tool),
            ),
        };
        assert_eq!(
            cells,
            [format!("`{tool}`").as_str(), rule, &default, &instead],
            "timeout rule for {tool}"
        );
    }
}
