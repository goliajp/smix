//! A tool that changes something answers with `verified` and `why`: whether
//! the change was read back, and when it was not, the reason.
//!
//! The answer is asked of the server over stdio where a tool can run with
//! no device (`smix_release`). The others need a simulator to be called at
//! all, so which read each one answers from is read from its source: the
//! tool's own body, comments and the insides of strings taken out, names
//! exactly the reads listed here for it and no other.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// A tool that changes the device, the app or this session.
struct Changing {
    name: &'static str,
    /// The `ReadBack::` constructors its body calls, sorted.
    reads: &'static [&'static str],
    /// The `read_back::` reasons it gives when it answers
    /// `ReadBack::unread`, sorted.
    reasons: &'static [&'static str],
}

const CHANGING: [Changing; 16] = [
    Changing {
        name: "smix_clear_app_data",
        reads: &["of_cleared"],
        reasons: &[],
    },
    Changing {
        name: "smix_double_tap",
        reads: &["unread"],
        reasons: &["DOUBLE_TAP", "NO_TARGET"],
    },
    Changing {
        name: "smix_drag",
        reads: &["unread"],
        reasons: &["DRAG"],
    },
    Changing {
        name: "smix_fill",
        reads: &["of_typed"],
        reasons: &[],
    },
    Changing {
        name: "smix_hide_keyboard",
        reads: &["of_keyboard"],
        reasons: &[],
    },
    Changing {
        name: "smix_launch_app",
        reads: &["from_verdict"],
        reasons: &[],
    },
    Changing {
        name: "smix_long_press",
        reads: &["unread"],
        reasons: &["LONG_PRESS", "NO_TARGET"],
    },
    Changing {
        name: "smix_open_url",
        reads: &["unread"],
        reasons: &["OPEN_URL"],
    },
    Changing {
        name: "smix_press_key",
        reads: &["of_back", "of_key"],
        reasons: &[],
    },
    Changing {
        name: "smix_release",
        reads: &["of_release", "unread"],
        reasons: &["NOTHING_BOUND", "RUNNER_LEFT"],
    },
    // the scroll itself ends only on a look that found the target
    Changing {
        name: "smix_scroll",
        reads: &["verified"],
        reasons: &[],
    },
    Changing {
        name: "smix_stop_app",
        reads: &["from_verdict"],
        reasons: &[],
    },
    Changing {
        name: "smix_swipe",
        reads: &["unread"],
        reasons: &["SWIPE"],
    },
    Changing {
        name: "smix_tap",
        reads: &["of_touch", "unread"],
        reasons: &["NO_TARGET"],
    },
    Changing {
        name: "smix_tap_then_screenshot",
        reads: &["of_touch"],
        reasons: &[],
    },
    Changing {
        name: "smix_use",
        reads: &["of_release", "of_runner"],
        reasons: &[],
    },
];

/// The identifiers that follow each `prefix` in `body`, sorted, once each.
fn named_after<'a>(body: &'a str, prefix: &str) -> BTreeSet<&'a str> {
    body.match_indices(prefix)
        .map(|(at, _)| {
            let rest = &body[at + prefix.len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect()
}

#[test]
fn the_body_of_a_tool_ends_at_its_own_brace_and_holds_no_comment() {
    let tools = super::tool_bodies::tools();
    let release = &tools["smix_release"];
    assert!(release.starts_with('{') && release.ends_with('}'));
    assert!(release.contains("self.session.release()"), "{release}");
    assert!(!release.contains("//"), "{release}");
    assert!(!release.contains("nothing was bound"), "{release}");
    // the helper after the last tool of its file is not part of that tool
    assert!(!tools["smix_press_key"].contains("app_is_running"));
    assert_eq!(
        super::tool_bodies::code_only(
            "a // ReadBack::verified()\nb(\"ReadBack::verified() {\", '{', '\\'')"
        ),
        "a \nb(\"\", , )"
    );
}

#[test]
fn the_tools_that_change_something_answer_through_one_function() {
    let tools = super::tool_bodies::tools();
    assert_eq!(tools.len(), 25, "{:?}", tools.keys().collect::<Vec<_>>());
    let answering: Vec<&str> = tools
        .iter()
        .filter(|(_, body)| body.contains("tap_report::acted("))
        .map(|(name, _)| name.as_str())
        .collect();
    let changing: Vec<&str> = CHANGING.iter().map(|tool| tool.name).collect();
    assert_eq!(
        answering, changing,
        "the tools that answer with verified / why are not the ones that change something"
    );
    let mut reading = 0;
    for (name, body) in &tools {
        if changing.contains(&name.as_str()) {
            assert!(
                !body.contains("CallToolResult") && !body.contains("structured_content"),
                "{name} builds a result of its own, which says nothing of whether it was read back"
            );
        } else {
            assert!(
                !body.contains("ReadBack"),
                "{name} only reads and answers as if it had changed something"
            );
            reading += 1;
        }
    }
    assert_eq!(reading, 9);
}

#[test]
fn each_tool_answers_from_the_read_that_is_its_own() {
    let tools = super::tool_bodies::tools();
    let mut walked = 0;
    for tool in CHANGING {
        let body = &tools[tool.name];
        let reads: Vec<&str> = named_after(body, "ReadBack::").into_iter().collect();
        assert_eq!(
            reads, tool.reads,
            "{}: the read-backs its body names are not the ones it is to answer from",
            tool.name
        );
        let given = body.matches("ReadBack::unread(").count();
        let reasons = named_after(body, "ReadBack::unread(read_back::");
        assert_eq!(
            body.matches("ReadBack::unread(read_back::").count(),
            given,
            "{}: an unverified answer gives a reason that is not one of the kept sentences",
            tool.name
        );
        assert_eq!(
            reasons.into_iter().collect::<Vec<_>>(),
            tool.reasons,
            "{}: the reasons it gives for an unverified answer",
            tool.name
        );
        walked += 1;
    }
    assert_eq!(walked, 16);
}

/// In a chain the layer the tree resolved had its landing checked like any
/// other tap; only a point or an OCR hit has nothing to be compared with.
#[test]
fn a_tap_reports_the_hit_check_of_a_chain_layer_the_tree_resolved() {
    let tools = super::tool_bodies::tools();
    let tap = &tools["smix_tap"];
    assert_eq!(
        tap.matches("ReadBack::of_touch(").count(),
        2,
        "smix_tap reads the hit check once for a single selector and once for a chain's layer"
    );
    assert!(
        !tap.contains("map(|_| true)"),
        "smix_tap drops what a touch answered"
    );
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

/// Nothing was done and nothing was read, so nothing is verified.
#[test]
fn a_release_with_nothing_bound_is_not_verified_and_says_so() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_smix-mcp"))
        // nothing listens on port 1 and the only adb fails: no adb server
        // of the machine is asked, and none is started
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env_remove("ANDROID_SDK_ROOT")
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
    assert_eq!(
        fields["verified"], false,
        "nothing was done and nothing read, and it answered verified: {answer}"
    );
    let why = "nothing was bound, so there was nothing to read back";
    assert_eq!(fields["why"], why, "{answer}");
    assert_eq!(
        text.lines().last(),
        Some(format!("verified: false — {why}").as_str()),
        "the text says what the fields say: {text}"
    );
}
