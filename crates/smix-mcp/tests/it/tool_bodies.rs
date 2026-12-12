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
/// opens the function to the one that closes it.
pub(crate) fn tools() -> BTreeMap<String, String> {
    let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = BTreeMap::new();
    for (_, text) in super::source_tree::files(&src_dir, "rs") {
        let code = code_only(&text);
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
