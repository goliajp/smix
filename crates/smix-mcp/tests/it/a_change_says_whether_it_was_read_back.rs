//! A tool that changes something answers with `verified` and `why`: whether
//! the change was read back, and when it was not, the reason.
//!
//! The answer is asked of the server over stdio where a tool can run with
//! no device (`smix_release`). The others need a simulator to be called at
//! all, so which read each one answers from is read from its source: the
//! tool's own body, comments and the insides of strings taken out, names
//! exactly the reads listed here for it and no other.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

/// A tool that changes the device, the app or this session.
struct Changing {
    name: &'static str,
    /// The `ReadBack::` constructors its body calls, sorted.
    reads: &'static [&'static str],
    /// The `read_back::` reasons it gives when it answers
    /// `ReadBack::unverified`, sorted.
    reasons: &'static [&'static str],
}

const CHANGING: [Changing; 12] = [
    Changing {
        name: "smix_drag",
        reads: &["unverified"],
        reasons: &["DRAG"],
    },
    Changing {
        name: "smix_fill",
        reads: &["of_fill"],
        reasons: &[],
    },
    Changing {
        name: "smix_launch_app",
        reads: &["of_app"],
        reasons: &[],
    },
    Changing {
        name: "smix_long_press",
        reads: &["unverified"],
        reasons: &["LONG_PRESS", "NO_TARGET"],
    },
    Changing {
        name: "smix_press_key",
        reads: &["of_key"],
        reasons: &[],
    },
    Changing {
        name: "smix_release",
        reads: &["of_runner", "unverified"],
        reasons: &["NOTHING_BOUND"],
    },
    // the scroll itself ends only on a look that found the target
    Changing {
        name: "smix_scroll",
        reads: &["verified"],
        reasons: &[],
    },
    Changing {
        name: "smix_stop_app",
        reads: &["of_app"],
        reasons: &[],
    },
    Changing {
        name: "smix_swipe",
        reads: &["unverified"],
        reasons: &["SWIPE"],
    },
    Changing {
        name: "smix_tap",
        reads: &["of_touch", "unverified"],
        reasons: &["NO_TARGET"],
    },
    Changing {
        name: "smix_tap_then_screenshot",
        reads: &["of_touch"],
        reasons: &[],
    },
    Changing {
        name: "smix_use",
        reads: &["of_runner"],
        reasons: &[],
    },
];

/// `text` with comments removed and the inside of every string and
/// character literal blanked, so a word in one is not taken for code and a
/// brace in one is not counted.
fn code_only(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '"' {
            out.push('"');
            i += 1;
            while chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            out.push('"');
            i += 1;
        } else if c == '\'' && next == Some('\\') {
            i += 3;
            while chars[i] != '\'' {
                i += 1;
            }
            i += 1;
        } else if c == '\'' && chars.get(i + 2) == Some(&'\'') {
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Every tool under `src/`, by name, with its own body: from the brace that
/// opens the function to the one that closes it.
fn tools() -> BTreeMap<String, String> {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(&src_dir).expect("src/").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let code = code_only(&std::fs::read_to_string(&path).expect("a source file"));
        for part in code.split("async fn smix_").skip(1) {
            let name: String = part
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            let open = part.find('{').expect("a tool has a body");
            let mut depth = 0usize;
            let mut close = None;
            for (at, c) in part[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(open + at);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let close = close.expect("the tool's body closes");
            out.insert(format!("smix_{name}"), part[open..=close].to_string());
        }
    }
    out
}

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
    let tools = tools();
    let release = &tools["smix_release"];
    assert!(release.starts_with('{') && release.ends_with('}'));
    assert!(release.contains("self.session.release()"), "{release}");
    assert!(!release.contains("//"), "{release}");
    assert!(!release.contains("nothing was bound"), "{release}");
    // the helper after the last tool of its file is not part of that tool
    assert!(!tools["smix_press_key"].contains("app_is_running"));
    assert_eq!(
        code_only("a // ReadBack::verified()\nb(\"ReadBack::verified() {\", '{', '\\'')"),
        "a \nb(\"\", , )"
    );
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
    let changing: Vec<&str> = CHANGING.iter().map(|tool| tool.name).collect();
    assert_eq!(
        answering, changing,
        "the tools that answer with verified / why are not the twelve that change something"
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
    let tools = tools();
    let mut walked = 0;
    for tool in CHANGING {
        let body = &tools[tool.name];
        let reads: Vec<&str> = named_after(body, "ReadBack::").into_iter().collect();
        assert_eq!(
            reads, tool.reads,
            "{}: the read-backs its body names are not the ones it is to answer from",
            tool.name
        );
        let given = body.matches("ReadBack::unverified(").count();
        let reasons = named_after(body, "ReadBack::unverified(read_back::");
        assert_eq!(
            body.matches("ReadBack::unverified(read_back::").count(),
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
    assert_eq!(walked, 12);
}

/// In a chain the layer the tree resolved had its landing checked like any
/// other tap; only a point or an OCR hit has nothing to be compared with.
#[test]
fn a_tap_reports_the_hit_check_of_a_chain_layer_the_tree_resolved() {
    let tools = tools();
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

/// The reasons the command line gives for the same three commands are not
/// written a second time here: this crate hands on the ones both read.
#[test]
fn the_reasons_shared_with_the_command_line_are_defined_once() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/read_back.rs");
    let code = code_only(&std::fs::read_to_string(src).expect("src/read_back.rs"));
    let mut walked = 0;
    for name in ["DRAG", "PRESS_KEY", "SWIPE"] {
        assert!(
            !code.contains(&format!("const {name}:")),
            "read_back.rs writes {name} itself, apart from the sentence `smix` gives"
        );
        walked += 1;
    }
    assert_eq!(walked, 3);
    assert_eq!(
        code.matches("pub use smix_input::unread::{DRAG, PRESS_KEY, SWIPE};")
            .count(),
        1,
        "the three reasons are handed on from the crate both surfaces read"
    );
}

/// `verified: true` is answered only by the constructor that is handed
/// what was read, and nothing outside its file builds an answer by hand.
#[test]
fn a_verified_answer_is_built_only_from_a_value_that_was_read() {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut files, mut calls, mut own) = (0, 0, None);
    for entry in std::fs::read_dir(&src_dir).expect("src/").flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        files += 1;
        let code = code_only(&std::fs::read_to_string(&path).expect("a source file"));
        assert_eq!(
            code.matches("ReadBack::verified()").count(),
            0,
            "{} answers verified: true and hands over nothing it read",
            path.display()
        );
        if path.file_name().is_some_and(|n| n == "read_back.rs") {
            own = Some(code);
            continue;
        }
        calls += code.matches("ReadBack::verified(").count();
        assert_eq!(
            code.matches("ReadBack {").count(),
            0,
            "{} builds an answer by hand",
            path.display()
        );
    }
    assert_eq!(files, 15, "source files read");
    assert_eq!(calls, 1, "tools that answer verified: true themselves");
    let own = own.expect("src/read_back.rs");
    let production = own.split("#[cfg(test)]").next().expect("the first part");
    assert_eq!(
        production.matches("verified: true").count(),
        1,
        "read_back.rs writes verified: true in one place"
    );
    assert_eq!(
        production.matches("pub verified:").count(),
        0,
        "the answer's fields can be written from outside read_back.rs"
    );
}
