//! The source of the server's tools, read as code: comments taken out and
//! the inside of strings blanked, each tool by name with its own body.

use std::collections::BTreeMap;

/// `text` with comments removed and the inside of every string and
/// character literal blanked, so a word in one is not taken for code and a
/// brace in one is not counted.
pub(crate) fn code_only(text: &str) -> String {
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
/// opens the function to the one that closes it. A tool that hands its
/// whole answer to a library function (`key_report::press`) has that
/// function's body after its own, since the answer is made there.
pub(crate) fn tools() -> BTreeMap<String, String> {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeMap::new();
    let mut handed_to = BTreeMap::new();
    for (path, text) in super::source_tree::files(&src_dir, "rs") {
        let code = code_only(&text);
        if path.ends_with("key_report.rs") {
            for (call, begins) in [
                ("key_report::press(", "pub async fn press("),
                ("key_report::hide_keyboard(", "pub async fn hide_keyboard("),
            ] {
                let part = code.split(begins).nth(1).expect(call);
                handed_to.insert(call, braced(part).to_string());
            }
        }
        for part in code.split("async fn smix_").skip(1) {
            let name: String = part
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            out.insert(format!("smix_{name}"), braced(part).to_string());
        }
    }
    assert_eq!(
        handed_to.len(),
        2,
        "the library functions a tool hands its answer to"
    );
    for body in out.values_mut() {
        for (call, handed) in &handed_to {
            if body.contains(call) {
                body.push_str(handed);
            }
        }
    }
    out
}

/// From the brace that opens `part`'s first body to the one that closes it.
fn braced(part: &str) -> &str {
    let open = part.find('{').expect("a function has a body");
    let mut depth = 0usize;
    for (at, c) in part[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &part[open..=open + at];
                }
            }
            _ => {}
        }
    }
    panic!("the function's body closes")
}
