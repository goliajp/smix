//! A tool that changes something answers with `verified` and `why`: whether
//! the change was read back, and when it was not, the reason.
//!
//! The answer is asked of the server over stdio where a tool can run with
//! no device (`smix_release`). Which tools answer this way is read from
//! the source, since the others need a simulator to be called at all: the
//! twelve that change something end every success through one function,
//! and the nine that only read never do.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// The tools that change the device, the app or this session.
const CHANGING: [&str; 12] = [
    "smix_drag",
    "smix_fill",
    "smix_launch_app",
    "smix_long_press",
    "smix_press_key",
    "smix_release",
    "smix_scroll",
    "smix_stop_app",
    "smix_swipe",
    "smix_tap",
    "smix_tap_then_screenshot",
    "smix_use",
];

/// The tools whose change leaves nothing to read, each with the constant
/// its reason is kept under.
const NOTHING_TO_READ: [(&str, &str); 3] = [
    ("smix_swipe", "read_back::SWIPE"),
    ("smix_drag", "read_back::DRAG"),
    ("smix_press_key", "read_back::PRESS_KEY"),
];

/// Every tool under `src/`, by name, with the source from its signature to
/// the next tool's.
fn tools() -> BTreeMap<String, String> {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&src_dir).expect("src/").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        for part in text.split("async fn smix_").skip(1) {
            let name: String = part
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            out.insert(format!("smix_{name}"), part.to_string());
        }
    }
    out
}

#[test]
fn the_twelve_tools_that_change_something_answer_through_one_function() {
    let tools = tools();
    assert_eq!(tools.len(), 21, "{:?}", tools.keys().collect::<Vec<_>>());
    let answering: Vec<&str> = tools
        .iter()
        .filter(|(_, body)| body.contains("tap_report::acted("))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        answering, CHANGING,
        "the tools that answer with verified / why are not the twelve that change something"
    );
    for name in CHANGING {
        assert!(
            !tools[name].contains("CallToolResult::success("),
            "{name} still has a success that says nothing of whether it was read back"
        );
    }
}

#[test]
fn a_change_that_leaves_nothing_to_read_says_so_in_the_words_the_command_line_uses() {
    let tools = tools();
    let mut walked = 0;
    for (name, reason) in NOTHING_TO_READ {
        let body = &tools[name];
        assert!(
            body.contains(&format!("ReadBack::unverified({reason})")),
            "{name} does not answer verified: false with {reason}"
        );
        assert!(
            !body.contains("ReadBack::verified()"),
            "{name} claims a read it cannot make"
        );
        walked += 1;
    }
    assert_eq!(walked, 3);
}

fn call(
    stdin: &mut impl Write,
    stdout: &mut impl BufRead,
    id: u32,
    method: &str,
    params: serde_json::Value,
) -> serde_json::Value {
    let request =
        serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    writeln!(stdin, "{request}").expect("write");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("read");
    let answer: serde_json::Value = serde_json::from_str(&line)
        .unwrap_or_else(|e| panic!("not JSON-RPC on stdout: {line:?} ({e})"));
    assert_eq!(answer["id"], id, "{answer}");
    answer
}

#[test]
fn a_release_with_nothing_bound_answers_verified_beside_its_sentence() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_smix-mcp"))
        .env("SMIX_RUNNER_PORT", "1")
        .env_remove("SMIX_UDID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("smix-mcp spawns");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));
    call(
        &mut stdin,
        &mut stdout,
        1,
        "initialize",
        serde_json::json!({
            "protocolVersion": "2024-11-05", "capabilities": {},
            "clientInfo": {"name": "t", "version": "0"}
        }),
    );
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .expect("write");
    let answer = call(
        &mut stdin,
        &mut stdout,
        2,
        "tools/call",
        serde_json::json!({"name": "smix_release", "arguments": {}}),
    );
    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();

    let result = &answer["result"];
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no text in {answer}"));
    assert!(text.starts_with("nothing was bound"), "{text}");
    let Some(fields) = result["structuredContent"].as_object() else {
        panic!("smix_release answered with no structured result to read verified from: {answer}");
    };
    assert_eq!(fields["ok"], true, "{answer}");
    assert_eq!(fields["verified"], true, "{answer}");
    assert!(
        fields.get("why").is_some_and(serde_json::Value::is_null),
        "why is null when verified is true: {answer}"
    );
    assert_eq!(
        text.lines().last(),
        Some("verified: true"),
        "the text says what the fields say: {text}"
    );
}
