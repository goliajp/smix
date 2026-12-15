//! The public methods of `App` that reach a control action a physical
//! device is asked about, read from the source, so that a new one is in the
//! list the moment it is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use smix_sdk::consent;
use smix_sdk::device_control::ACTION_LEVELS;

struct Method {
    public: bool,
    body: String,
}

pub(super) fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// The code of a file: no comment lines, and no trailing test module. Every
/// other `#[cfg(test)]` item stays: a gated item is still in the file, and
/// scanning it can only over-report.
pub(super) fn code(path: &Path) -> String {
    let text = std::fs::read_to_string(path).expect("a source file");
    without_trailing_test_module(&text)
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .fold(String::new(), |code, line| code + line + "\n")
}

/// The text before a trailing test module: a column-0 `#[cfg(test)]` line,
/// then only blank or column-0 attribute lines, then a column-0 `mod <ident> {`
/// whose column-0 closing `}` is followed by nothing but whitespace.
pub(super) fn without_trailing_test_module(text: &str) -> &str {
    let lines: Vec<&str> = text.lines().collect();
    let Some(close) = lines.iter().rposition(|l| !l.trim().is_empty()) else {
        return text;
    };
    if lines[close] != "}" {
        return text;
    }
    for (at, line) in lines.iter().enumerate().take(close).rev() {
        if *line != "#[cfg(test)]" {
            continue;
        }
        let rest = &lines[at + 1..];
        let Some(open) = rest
            .iter()
            .position(|l| !(l.trim().is_empty() || l.starts_with("#[")))
        else {
            continue;
        };
        let opens = rest[open]
            .strip_prefix("mod ")
            .and_then(|m| m.strip_suffix(" {"))
            .is_some_and(|name| {
                !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
            });
        let first_close = at + 1 + open + rest[open..].iter().position(|l| *l == "}").unwrap_or(0);
        if opens && first_close == close {
            let cut: usize = lines[..at].iter().map(|l| l.len() + 1).sum();
            return &text[..cut.min(text.len())];
        }
        return text;
    }
    text
}

/// The methods of an `impl` block, by name: each one ends at a brace at the
/// depth it begins at.
fn methods(block: &str, into: &mut BTreeMap<String, Method>) {
    for part in block.split("\n    }\n") {
        let head = part
            .lines()
            .find(|l| l.starts_with("    ") && !l.starts_with("     ") && l.contains("fn "));
        let Some((before, named)) = head.and_then(|head| head.split_once("fn ")) else {
            continue;
        };
        let name = named.split(['(', '<']).next().unwrap_or_default();
        let method = Method {
            public: before.trim_start().starts_with("pub "),
            body: part.to_string(),
        };
        into.insert(name.to_string(), method);
    }
}

fn of_app() -> BTreeMap<String, Method> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut found = BTreeMap::new();
    for file in files {
        let code = code(&file);
        for block in code.split("\nimpl ").skip(1) {
            if block.starts_with("App {") {
                let block = block.split("\n}\n").next().unwrap_or_default();
                methods(block, &mut found);
            }
        }
    }
    found
}

/// The actions that ask, with the methods of `App` that reach each, through
/// another method of `App` or not.
pub(super) fn reaching() -> BTreeMap<&'static str, BTreeSet<String>> {
    let methods = of_app();
    let asking = ACTION_LEVELS.iter().map(|(action, _)| *action);
    asking
        .filter(|action| consent::asks(action))
        .map(|action| (action, format!(".{action}(")))
        .chain([(
            consent::RESET_APP_DATA,
            "consent::RESET_APP_DATA".to_string(),
        )])
        .map(|(action, sent)| {
            let mut reach: BTreeSet<String> = methods
                .iter()
                .filter(|(_, m)| m.body.contains(&sent))
                .map(|(name, _)| name.clone())
                .collect();
            loop {
                let through: Vec<String> = methods
                    .iter()
                    .filter(|(name, m)| {
                        !reach.contains(*name)
                            && reach.iter().any(|r| m.body.contains(&format!("self.{r}(")))
                    })
                    .map(|(name, _)| name.clone())
                    .collect();
                if through.is_empty() {
                    break;
                }
                reach.extend(through);
            }
            reach.retain(|name| methods[name].public);
            (action, reach)
        })
        .collect()
}

#[test]
fn every_action_that_asks_is_reached_by_a_method_read_from_the_source() {
    let reaching = reaching();
    assert_eq!(reaching.len(), 12, "{reaching:?}");
    for (action, methods) in &reaching {
        assert!(!methods.is_empty(), "no method of App reaches {action}");
    }
    // one that calls another, and one on a line of its own after `self.device`
    let clears = &reaching["clear_app_sandbox"];
    assert!(clears.contains("clear_app_data"), "{clears:?}");
    assert!(reaching["uninstall"].contains("uninstall"));
}
