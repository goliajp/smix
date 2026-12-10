//! The workspace's production Rust, for the tests that hold every crate to
//! one rule about failures.
//!
//! Each file under a crate's `src` comes back with comments and the insides
//! of string and character literals blanked, and with every item under
//! `#[cfg(test)]` blanked too; a file that is such an item's module is left
//! out. Blanking keeps every byte's position, so a line number read off the
//! result is the line in the file.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// One production source file.
pub struct Source {
    /// Path from the directory the crates sit in, `/`-separated.
    pub rel: String,
    /// The text, blanked as the module says.
    pub code: String,
}

impl Source {
    /// The 1-based line a byte offset is on.
    pub fn line(&self, at: usize) -> usize {
        self.code[..at].matches('\n').count() + 1
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("a source directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn blank(bytes: &mut [u8], from: usize, to: usize) {
    for b in &mut bytes[from..to] {
        if *b != b'\n' {
            *b = b' ';
        }
    }
}

/// The end of the raw string opening at `at` (an `r`), if one opens there:
/// the positions of its first and last inner byte.
fn raw_string(src: &[u8], at: usize) -> Option<(usize, usize)> {
    let mut i = at + 1;
    while src.get(i) == Some(&b'#') {
        i += 1;
    }
    if src.get(i) != Some(&b'"') {
        return None;
    }
    let hashes = i - at - 1;
    let inner = i + 1;
    let mut j = inner;
    loop {
        if src[j] == b'"'
            && src[j + 1..]
                .iter()
                .take(hashes)
                .filter(|b| **b == b'#')
                .count()
                == hashes
        {
            return Some((inner, j));
        }
        j += 1;
    }
}

/// The text with comments and the insides of literals turned to spaces.
pub fn code_only(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with(b"//") {
            let end = rest
                .iter()
                .position(|b| *b == b'\n')
                .map_or(src.len(), |n| i + n);
            blank(&mut out, i, end);
            i = end;
        } else if rest.starts_with(b"/*") {
            let (mut depth, mut j) = (1, i + 2);
            while depth > 0 {
                if src[j..].starts_with(b"/*") {
                    depth += 1;
                    j += 2;
                } else if src[j..].starts_with(b"*/") {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(&mut out, i, j);
            i = j;
        } else if src[i] == b'r' && (i == 0 || !is_word(src[i - 1]) || src[i - 1] == b'b') {
            match raw_string(src, i) {
                Some((inner, close)) => {
                    blank(&mut out, inner, close);
                    i = close + 1;
                }
                None => i += 1,
            }
        } else if src[i] == b'"' {
            let mut j = i + 1;
            while src[j] != b'"' {
                j += if src[j] == b'\\' { 2 } else { 1 };
            }
            blank(&mut out, i + 1, j);
            i = j + 1;
        } else if src[i] == b'\'' {
            // a character literal closes after one character or one escape;
            // anything else that starts this way is a lifetime
            let close = if src.get(i + 1) == Some(&b'\\') {
                src[i + 2..]
                    .iter()
                    .position(|b| *b == b'\'')
                    .map(|n| i + 3 + n)
            } else {
                let width = text[i + 1..].chars().next().map_or(0, char::len_utf8);
                (width > 0 && src.get(i + 1 + width) == Some(&b'\'')).then_some(i + 1 + width)
            };
            match close {
                Some(close) => {
                    blank(&mut out, i + 1, close);
                    i = close + 1;
                }
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    String::from_utf8(out).expect("blanking leaves ascii where it wrote")
}

/// The index just past the bracket that closes the one at `open`.
pub fn closing(code: &str, open: usize) -> usize {
    let bytes = code.as_bytes();
    let mut depth = 0usize;
    for (i, b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
    }
    panic!("a bracket that never closes at byte {open}");
}

/// The end of the item starting at `at`: past its `;`, or past the block
/// its first `{` opens.
fn item_end(code: &str, at: usize) -> usize {
    let bytes = code.as_bytes();
    let mut i = at;
    loop {
        match bytes[i] {
            b';' => return i + 1,
            b'{' => return closing(code, i),
            b'(' | b'[' => i = closing(code, i),
            _ => i += 1,
        }
    }
}

/// Whether an attribute's inside compiles its item for tests only.
fn test_only(attribute: &str) -> bool {
    let inside: String = attribute.split_whitespace().collect();
    inside == "cfg(test)" || inside.starts_with("cfg(all(test,")
}

/// Where a module declared as `mod name;` in `file` keeps its text.
fn module_file(file: &Path, name: &str, path_attribute: Option<&str>) -> PathBuf {
    let dir = file.parent().expect("a source file's directory");
    let stem = file.file_stem().expect("a stem").to_str().expect("utf-8");
    let base = match stem {
        "mod" | "lib" | "main" => dir.to_path_buf(),
        _ => dir.join(stem),
    };
    let candidates = match path_attribute {
        Some(given) => vec![dir.join(given)],
        None => vec![
            base.join(format!("{name}.rs")),
            base.join(name).join("mod.rs"),
        ],
    };
    let found: Vec<&PathBuf> = candidates.iter().filter(|c| c.is_file()).collect();
    assert_eq!(
        found.len(),
        1,
        "{}: the file of `mod {name};`",
        file.display()
    );
    found[0].clone()
}

/// Blanks the items under a test-only attribute and returns the files that
/// are such an item's module.
fn without_tests(file: &Path, original: &str, code: &str) -> (String, Vec<PathBuf>) {
    let mut out = code.as_bytes().to_vec();
    let mut modules = Vec::new();
    let mut from = 0;
    while let Some(found) = code[from..].find("#[") {
        let start = from + found;
        let end = closing(code, start + 1);
        from = end;
        if !test_only(&code[start + 2..end - 1]) {
            continue;
        }
        let mut path_attribute = None;
        let mut item = end;
        loop {
            item += code[item..].len() - code[item..].trim_start().len();
            if !code[item..].starts_with("#[") {
                break;
            }
            let attribute_end = closing(code, item + 1);
            let inside: String = code[item + 2..attribute_end - 1]
                .split_whitespace()
                .collect();
            if inside.starts_with("path=") {
                let quoted = &original[item..attribute_end];
                path_attribute = quoted.split('"').nth(1);
            }
            item = attribute_end;
        }
        let item_end = item_end(code, item);
        let head = code[item..item_end]
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ");
        if let Some(name) = head.strip_prefix("mod ").and_then(|m| m.strip_suffix(';')) {
            modules.push(module_file(file, name.trim(), path_attribute));
        }
        blank(&mut out, start, item_end);
        from = item_end;
    }
    (
        String::from_utf8(out).expect("ascii where blanked"),
        modules,
    )
}

/// Every production source file of every crate, in path order.
pub fn production() -> Vec<Source> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let crates = crates
        .canonicalize()
        .expect("the directory the crates sit in");
    let mut files = Vec::new();
    for entry in fs::read_dir(&crates).expect("the crates") {
        let src = entry.expect("a crate").path().join("src");
        if src.is_dir() {
            walk(&src, &mut files);
        }
    }
    files.sort();
    let mut kept = Vec::new();
    let mut test_modules = BTreeSet::new();
    for file in &files {
        let original = fs::read_to_string(file).expect("a source file");
        let (code, modules) = without_tests(file, &original, &code_only(&original));
        test_modules.extend(modules);
        kept.push((file.clone(), code));
    }
    let under_a_test_module = |file: &Path| {
        test_modules.iter().any(|m| {
            let directory = match m.file_name().and_then(|n| n.to_str()) {
                Some("mod.rs") => m.parent().expect("a directory").to_path_buf(),
                _ => m.with_extension(""),
            };
            file == m || file.starts_with(directory)
        })
    };
    kept.into_iter()
        .filter(|(file, _)| !under_a_test_module(file))
        .map(|(file, code)| {
            let rel = file.strip_prefix(&crates).expect("under the crates");
            let rel = rel.to_str().expect("utf-8").replace('\\', "/");
            Source { rel, code }
        })
        .collect()
}

/// Every place `word` stands as a whole word.
pub fn mentions(code: &str, word: &str) -> Vec<usize> {
    let bytes = code.as_bytes();
    code.match_indices(word)
        .map(|(at, _)| at)
        .filter(|at| {
            let before = at.checked_sub(1).map(|i| bytes[i]);
            let after = bytes.get(at + word.len()).copied();
            !before.is_some_and(is_word) && !after.is_some_and(is_word)
        })
        .collect()
}

/// The name of the innermost function whose body holds `at`.
pub fn enclosing_fn(code: &str, at: usize) -> &str {
    for start in mentions(&code[..at], "fn").into_iter().rev() {
        let name = code[start + 2..].trim_start();
        let name_len = name.bytes().take_while(|b| is_word(*b)).count();
        if name_len == 0 {
            // a function pointer type
            continue;
        }
        let after = start + code[start..].find(name).expect("the name") + name_len;
        let Some(open) = code[after..].find(['{', ';']).map(|n| after + n) else {
            continue;
        };
        if code.as_bytes()[open] == b'{' && closing(code, open) > at {
            return &name[..name_len];
        }
    }
    "(no function)"
}
