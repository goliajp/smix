//! Every call this crate makes on the runner client is in a function that
//! reads the error for a runner without the route, hands the error back as
//! it is, or is named here with why it makes no failure of it.
//!
//! Read off the source: the client's methods from the client, the calls
//! from this crate. Judged per function, so a function with two calls of
//! which one skips the reading is not caught.

use std::fs;
use std::path::{Path, PathBuf};

/// The functions a runner error goes through to be asked about.
pub(crate) const READS: [&str; 4] = ["told(", "failed(", "failed_as(", "refused("];

/// Calls whose error becomes no failure here: file, function, client method, why.
const MAKES_NO_FAILURE: [(&str, &str, &str, &str); 7] = [
    (
        "absent_route.rs",
        "hint",
        "identity",
        "the read of `/health` itself",
    ),
    (
        "android_notes.rs",
        "reader_caveat",
        "probe_status",
        "a note added to another failure; unread, the note is left out",
    ),
    (
        "ios_driver/input.rs",
        "reachable_after_all",
        "element_hittable",
        "a second opinion; unread, the first stands",
    ),
    (
        "ios_driver/input/reads.rs",
        "webview_eval",
        "webview_eval",
        "the app's own bridge, not a runner route",
    ),
    (
        "ios_space.rs",
        "refuse_if_spaces_disagree",
        "coordinate_space",
        "a check before the touch; unread, the touch is sent",
    ),
    (
        "point_tap.rs",
        "wait",
        "screenshot",
        "a look at the screen; unread, the screen is reported unseen",
    ),
    (
        "point_tap.rs",
        "tap",
        "tap_at_norm_coord",
        "the caller's own conversion is handed in and called on the error",
    ),
];

pub(crate) fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn word(s: &str) -> &str {
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(s.len());
    &s[..end]
}

/// The client's `async fn name(&self, …)` methods.
fn client_methods(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    sources(&root.join("smix-runner-client/src"), &mut files);
    let mut names = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("client source");
        for (at, _) in text.match_indices("async fn ") {
            let rest = &text[at + "async fn ".len()..];
            let name = word(rest);
            let Some(open) = rest.find('(') else { continue };
            if rest[open + 1..].trim_start().starts_with("&self") {
                names.push(name.to_string());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// Production code only: no comment lines, no trailing test module.
pub(crate) fn production(text: &str) -> String {
    let text = text
        .split("#[cfg(test)]\nmod tests {")
        .next()
        .expect("text");
    let mut kept = String::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        kept.push_str(line);
        kept.push('\n');
    }
    kept
}

/// The function a position is in: its name, and its text to the closing
/// brace at the indentation of its signature.
fn enclosing(text: &str, at: usize) -> (&str, &str) {
    let mut found = None;
    let mut offset = 0;
    for line in text[..at].split_inclusive('\n') {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let mut sig = trimmed;
        for prefix in ["pub(crate) ", "pub(super) ", "pub ", "async "] {
            sig = sig.strip_prefix(prefix).unwrap_or(sig);
        }
        if let Some(name) = sig.strip_prefix("fn ") {
            found = Some((word(name), offset, indent));
        }
        offset += line.len();
    }
    let (name, start, indent) = found.expect("a call outside any function");
    let close = format!("\n{}}}\n", " ".repeat(indent));
    let end = text[at..].find(&close).expect("the function's end") + at;
    (name, &text[start..end])
}

#[test]
fn every_call_on_the_runner_client_is_read_handed_back_or_named() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let methods = client_methods(&crates);
    assert!(methods.contains(&"foreground".to_string()), "{methods:?}");

    let src = crates.join("smix-driver/src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    files.sort();

    let (mut read, mut handed_back, mut unread) = (0, 0, Vec::new());
    let mut named = [0usize; MAKES_NO_FAILURE.len()];
    for file in &files {
        let rel = file.strip_prefix(&src).expect("under src");
        let rel = rel.to_str().expect("utf-8");
        if rel.ends_with("_tests.rs") {
            continue;
        }
        let text = production(&fs::read_to_string(file).expect("driver source"));
        for (at, _) in text.match_indices("runner") {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let after = &text[at + "runner".len()..];
            let after = after.strip_prefix("()").unwrap_or(after);
            let Some(called) = after.trim_start().strip_prefix('.') else {
                continue;
            };
            let method = word(called.trim_start());
            if !called.trim_start()[method.len()..].starts_with('(')
                || !methods.iter().any(|m| m == method)
            {
                continue;
            }
            let (function, body) = enclosing(&text, at);
            let signature = body.split('{').next().expect("a signature");
            if READS.iter().any(|r| body.contains(r)) {
                read += 1;
            } else if signature.contains("RunnerTransportError>") {
                handed_back += 1;
            } else if signature.contains("KeyFailure>") {
                // a key's failure can also hold a sentence, so the error is only
                // handed back where the call passes it on as it is;
                // `every_runner_error_in_a_key_failure_is_read` holds whoever
                // takes the failure apart to reading it
                let statement = text[at..].split(';').next().expect("a statement");
                if statement
                    .split_whitespace()
                    .collect::<String>()
                    .ends_with(").await?")
                {
                    handed_back += 1;
                } else {
                    unread.push(format!(
                        "{rel}: {function} calls {method} and keeps its error"
                    ));
                }
            } else if let Some(i) = MAKES_NO_FAILURE
                .iter()
                .position(|(f, g, m, _)| (*f, *g, *m) == (rel, function, method))
            {
                named[i] += 1;
            } else {
                unread.push(format!("{rel}: {function} calls {method}"));
            }
        }
    }
    assert_eq!(
        unread,
        Vec::<String>::new(),
        "a runner call whose error is not read for a runner without the route"
    );
    assert_eq!(named, [1; MAKES_NO_FAILURE.len()], "each named call, once");
    // the binding's input_text reads its error where it used to hand it back:
    // its answer is judged before it is returned
    // Android clear and fill now use the same call to tap before typing
    // the binding's fill reads what the runner is, then fills in one request or
    // clears and types in two
    // an Android fill at a place makes its own tap, which asks for a note
    // an Android turn reads its answer through the driver's own turn, and
    // the iOS turn that read nothing back is gone
    // the binding's tap by id reads its error: what the last look saw is
    // judged before it answers
    assert_eq!((read, handed_back), (66, 18));
}

/// Runner errors put into a result as words, where the call they came from
/// has already done what it was for: file, the words built, why it is not a
/// failure.
const SAID_IN_A_RESULT: [(&str, &str, &str); 1] = [(
    "ios_driver/keys.rs",
    "AfterKey::Unread(why)",
    "the key is already down when the keyboard is read again until the focus moves, \
     so a read that fails ends the looking, is said in the result's `why` and the \
     press is not reported as failed; a runner without `/keyboard-state` answers \
     `Ok(None)`, which the looking turns into a sentence of this crate's own",
)];

/// The scan above sees calls on the runner client; a runner error that a
/// function hands back and its caller turns into words is not one. Every
/// keyboard read after a key whose error becomes words is named here, and
/// any other is a sentence of this crate's own.
#[test]
fn every_runner_error_said_in_a_result_is_named() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    files.sort();
    let mut named = [0usize; SAID_IN_A_RESULT.len()];
    let (mut own, mut unnamed) = (0, Vec::new());
    for file in &files {
        let rel = file.strip_prefix(&src).expect("under src");
        let rel = rel.to_str().expect("utf-8");
        let text = production(&fs::read_to_string(file).expect("driver source"));
        for (at, _) in text.match_indices("AfterKey::Unread(") {
            let rest = &text[at + "AfterKey::Unread(".len()..];
            if rest.lines().next().is_some_and(|l| l.contains("=>")) {
                // a pattern, where the words are read
                continue;
            }
            if rest.trim_start().starts_with('"') {
                own += 1;
            } else if let Some(i) = SAID_IN_A_RESULT
                .iter()
                .position(|(f, w, _)| *f == rel && text[at..].starts_with(w))
            {
                named[i] += 1;
            } else {
                unnamed.push(format!("{rel}: {}", rest.lines().next().unwrap_or("")));
            }
        }
    }
    assert_eq!(
        unnamed,
        Vec::<String>::new(),
        "a runner error said in a result and not named"
    );
    assert_eq!(named, [1; SAID_IN_A_RESULT.len()], "each named one, once");
    // the sentence for a runner without the route is the looking's own read error
    assert_eq!(
        own, 0,
        "a sentence of this crate's own put in AfterKey::Unread"
    );
}
