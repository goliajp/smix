//! The tool descriptions agree with the bound table advertised over stdio.

use super::server::Server;
use smix_mcp::timeout::{FIND, Row, TABLE};

#[test]
fn what_a_tool_says_of_itself_matches_the_table() {
    let tools = Server::initialized().listed();
    let mut honours = 0;
    let mut refuses = 0;
    for row in TABLE {
        let name = match row {
            Row::Honours(row) => row.tool,
            Row::Refuses(row) => row.tool,
        };
        let tool = tools.iter().find(|tool| tool["name"] == name).expect(name);
        let said = tool["description"].as_str().expect("description");
        match row {
            Row::Honours(row) => {
                honours += 1;
                assert!(said.contains("timeoutMs"), "{name}: {said}");
                let words = format!("The default bound is {} s", row.usual().as_secs());
                assert!(said.contains(&words), "{name}: {said}");
                assert!(!said.contains("single probe, no waiting"), "{name}: {said}");
            }
            Row::Refuses(_) => {
                refuses += 1;
                assert!(said.contains("takes no timeoutMs"), "{name}: {said}");
            }
        }
    }
    assert_eq!((honours, refuses), (8, 1));

    let find = tools
        .iter()
        .find(|t| t["name"] == FIND.tool)
        .expect("find tool");
    let field = find["inputSchema"]["properties"]["timeoutMs"]["description"]
        .as_str()
        .expect("field description");
    let named: Vec<_> = field
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| word.starts_with("smix_"))
        .collect();
    assert_eq!(named, [FIND.tool]);
}
