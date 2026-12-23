//! Every tool that does to a phone what its owner is asked about is in one
//! table, and each has a test that calls it on a phone, sees it refused, gives
//! the opt-in and takes it back. The scan knows the methods by name and not a
//! call made through another function; what refuses is the device control.

use smix_mcp::ASKING_TOOLS;
use smix_simctl::registry::DeviceKind;

/// Methods of the SDK's `App` that reach an action a phone is asked about.
const ASKING_METHODS: [&str; 8] = [
    "clear_app_data",
    "launch_fresh",
    "uninstall",
    "set_clipboard",
    "add_media",
    "set_location",
    "reset_app_data_at",
    "keychain_reset",
];

#[test]
fn each_tool_that_asks_is_in_the_table_and_has_its_refusal_test() {
    let listed: Vec<String> = super::server::Server::initialized()
        .listed()
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name").to_string())
        .collect();
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    let own = file!().rsplit('/').next().expect("a file name");
    let others: Vec<(std::path::PathBuf, String)> = super::source_tree::files(&tests, "rs")
        .into_iter()
        .filter(|(path, _)| !path.ends_with(own))
        .collect();
    assert!(others.len() >= 40, "test files read: {}", others.len());

    assert!(!ASKING_TOOLS.is_empty(), "no tool is said to ask");
    for (tool, action) in ASKING_TOOLS {
        assert!(listed.iter().any(|name| name == tool), "{tool} is no tool");
        assert!(smix_sdk::consent::asks(action), "{action} asks nothing");
        let refusing: Vec<_> = others
            .iter()
            .filter(|(_, text)| {
                [*tool, "allow_destructive_by_id", "revoke_destructive_by_id"]
                    .iter()
                    .all(|word| text.contains(word))
            })
            .collect();
        assert_eq!(
            refusing.len(),
            1,
            "tests that see {tool} refused on a phone not opted in"
        );
        let kind = DeviceKind::PhysicalAndroid;
        if smix_mcp::session::drives(kind, "it").is_ok() {
            assert!(
                refusing[0].1.contains(kind.word()),
                "{} is driven, and {tool} is not seen refused on one",
                kind.word()
            );
        }
    }

    let tools = super::tool_bodies::tools();
    assert_eq!(tools.len(), listed.len());
    let calling: Vec<&str> = tools
        .iter()
        .filter(|(_, body)| {
            ASKING_METHODS
                .iter()
                .any(|method| body.contains(&format!(".{method}")))
        })
        .map(|(name, _)| name.as_str())
        .collect();
    let in_the_table: Vec<&str> = ASKING_TOOLS.iter().map(|(tool, _)| *tool).collect();
    assert_eq!(calling, in_the_table, "the tools that ask, and the table");
}
