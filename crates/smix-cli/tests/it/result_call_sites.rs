//! Where a command prints its result: the places under a source tree that
//! build a result from one of the table's constants and print it.

use std::path::{Path, PathBuf};

/// How many places under `root` build a result from the constant `name`
/// and print it. Code only: comments, literals, anything under
/// `#[cfg(test)]` and the result type's own files do not count, and a
/// result counts when the statement that builds it prints it or names it
/// for a later statement that does.
pub fn in_tree(root: &Path, src: &[(PathBuf, String)], name: &str) -> usize {
    let files: Vec<(&Path, Vec<u8>, Vec<String>)> = src
        .iter()
        .filter_map(|(path, text)| {
            let inside = path.strip_prefix(root).ok()?;
            let own = inside.starts_with("outcome") || inside == Path::new("outcome.rs");
            (!own).then(|| {
                let (code, test_mods) = without_tests(code(text));
                (path.as_path(), code, test_mods)
            })
        })
        .collect();
    let test_files: Vec<PathBuf> = files
        .iter()
        .flat_map(|(path, _, mods)| mods.iter().map(|m| children_of(path).join(m)))
        .collect();
    let is_test = |path: &Path| {
        test_files
            .iter()
            .any(|t| path.starts_with(t) || path == t.with_extension("rs"))
    };
    files
        .iter()
        .filter(|(path, ..)| !is_test(path))
        .map(|(_, code, _)| in_code(code, name))
        .sum()
}

/// The directory a file's `mod x;` declarations are looked up in.
fn children_of(file: &Path) -> PathBuf {
    let dir = file.parent().expect("a source file is in a directory");
    match file.file_stem().and_then(|s| s.to_str()) {
        Some("mod" | "main" | "lib") | None => dir.to_path_buf(),
        Some(stem) => dir.join(stem),
    }
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `text` with every comment and every string or character literal turned
/// to spaces, newlines kept, so a place in it is the same place in `text`.
fn code(text: &str) -> Vec<u8> {
    let src = text.as_bytes();
    let mut out = src.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for b in &mut out[from..to.min(src.len())] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        let end = if rest.starts_with(b"//") {
            i + rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
        } else if rest.starts_with(b"/*") {
            let (mut depth, mut j) = (1, i + 2);
            while depth > 0 && j < src.len() {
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
            j
        } else if let Some(hashes) = raw_string(src, i) {
            let mut close = vec![b'"'];
            close.extend(std::iter::repeat_n(b'#', hashes));
            let body = i + 2 + hashes;
            let at = src[body.min(src.len())..]
                .windows(close.len())
                .position(|w| w == close);
            at.map_or(src.len(), |at| body + at + close.len())
        } else if rest[0] == b'"' {
            let mut j = i + 1;
            while j < src.len() && src[j] != b'"' {
                j += if src[j] == b'\\' { 2 } else { 1 };
            }
            j + 1
        } else if rest[0] == b'\'' {
            match char_literal(rest) {
                Some(len) => i + len,
                None => {
                    i += 1;
                    continue;
                }
            }
        } else {
            i += 1;
            continue;
        };
        blank(&mut out, i, end);
        i = end;
    }
    out
}

/// The number of `#` of the raw string that opens at `i`, if one does.
fn raw_string(src: &[u8], i: usize) -> Option<usize> {
    let before = |n: usize| i.checked_sub(n).map(|at| src[at]);
    let starts = match before(1) {
        Some(b'b') => !before(2).is_some_and(is_ident),
        Some(b) => !is_ident(b),
        None => true,
    };
    if src[i] != b'r' || !starts {
        return None;
    }
    let hashes = src[i + 1..].iter().take_while(|b| **b == b'#').count();
    (src.get(i + 1 + hashes) == Some(&b'"')).then_some(hashes)
}

/// The length of the character literal `rest` opens with; `None` when the
/// quote opens a lifetime.
fn char_literal(rest: &[u8]) -> Option<usize> {
    if rest.get(1) == Some(&b'\\') {
        let close = rest.get(3..)?.iter().position(|b| *b == b'\'')?;
        return Some(3 + close + 1);
    }
    let wide = match *rest.get(1)? {
        b if b < 0x80 => 1,
        b if b >= 0xF0 => 4,
        b if b >= 0xE0 => 3,
        _ => 2,
    };
    (rest.get(1 + wide) == Some(&b'\'')).then_some(wide + 2)
}

/// `code` with every item under `#[cfg(test)]` turned to spaces, and the
/// names of the modules such an item declares in a file of their own.
fn without_tests(mut code: Vec<u8>) -> (Vec<u8>, Vec<String>) {
    const ATTR: &[u8] = b"#[cfg(test)]";
    let mut declared = Vec::new();
    while let Some(start) = code.windows(ATTR.len()).position(|w| w == ATTR) {
        let mut i = start + ATTR.len();
        // further attributes of the same item
        loop {
            i = skip_space(&code, i);
            if !from(&code, i).starts_with(b"#[") {
                break;
            }
            i = closing(&code, i + 1, b'[', b']') + 1;
        }
        let item = i;
        let mut round = 0usize;
        while i < code.len() {
            match code[i] {
                b'(' | b'[' => round += 1,
                b')' | b']' => round = round.saturating_sub(1),
                b';' | b'{' if round == 0 => break,
                _ => {}
            }
            i += 1;
        }
        let end = if code.get(i) == Some(&b'{') {
            closing(&code, i, b'{', b'}') + 1
        } else {
            let head = String::from_utf8_lossy(&code[item..i.min(code.len())]).into_owned();
            let mut words = head.split_whitespace().skip_while(|w| *w != "mod");
            if let (Some(_), Some(name)) = (words.next(), words.next()) {
                declared.push(name.to_string());
            }
            i + 1
        };
        let end = end.min(code.len());
        for b in &mut code[start..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    (code, declared)
}

/// Where the bracket opened at `open` closes; the end of `code` when it
/// never does.
fn closing(code: &[u8], open: usize, left: u8, right: u8) -> usize {
    let mut depth = 0usize;
    for (i, b) in code.iter().enumerate().skip(open) {
        if *b == left {
            depth += 1;
        } else if *b == right {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    code.len()
}

/// Where the expression that starts a method chain at some place goes.
enum Reach {
    /// `.print(` is called on it.
    Printed,
    /// Its statement ends at `end` without printing it, `out` blocks out
    /// from where the chain started.
    Ended { out: usize, end: usize },
    /// It is handed to something else, or is the value of its function.
    Lost,
}

fn from(code: &[u8], i: usize) -> &[u8] {
    &code[i.min(code.len())..]
}

/// The `}` that closes the block `i` is in.
fn block_end(code: &[u8], mut i: usize) -> Option<usize> {
    let mut depth = 0usize;
    loop {
        match code.get(i)? {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' if depth == 0 => return Some(i),
            b')' | b']' if depth == 0 => return None,
            b'}' | b')' | b']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
}

/// Whether what starts at `i` is another arm of a match: a `=>` comes
/// before its statement or its block ends.
fn is_arm(code: &[u8], mut i: usize) -> bool {
    let mut depth = 0usize;
    while let Some(b) = code.get(i) {
        match b {
            b'=' if depth == 0 && code.get(i + 1) == Some(&b'>') => return true,
            b';' | b'}' if depth == 0 => return false,
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    false
}

fn skip_space(code: &[u8], mut i: usize) -> usize {
    while code.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// Follow the value that a chain starting at `from` produces: through its
/// method calls, out of the blocks and match arms it is the value of.
fn reach(code: &[u8], start: usize) -> Reach {
    let (mut i, mut out) = (start, 0usize);
    loop {
        i = skip_space(code, i);
        let rest = from(code, i);
        if rest.starts_with(b".print(") {
            return Reach::Printed;
        }
        match rest.first() {
            Some(b'.') => {
                i = skip_space(code, i + 1);
                while code.get(i).is_some_and(|b| is_ident(*b)) {
                    i += 1;
                }
                // a turbofish, then the arguments
                i = skip_space(code, i);
                if from(code, i).starts_with(b"::<") {
                    i = closing(code, i + 2, b'<', b'>') + 1;
                }
                if code.get(i) == Some(&b'(') {
                    i = closing(code, i, b'(', b')') + 1;
                }
            }
            Some(b'?') => i += 1,
            Some(b';') => return Reach::Ended { out, end: i + 1 },
            Some(b'}') => {
                out += 1;
                i += 1;
            }
            // the other arms of a match, or the other fields of a literal
            Some(b',') => match block_end(code, i + 1) {
                Some(end) => i = end,
                None => return Reach::Lost,
            },
            Some(_)
                if out > 0
                    && rest.starts_with(b"else")
                    && !rest.get(4).is_some_and(|b| is_ident(*b)) =>
            {
                // the other side of a choice has the same value
                let mut round = 0usize;
                i += 4;
                loop {
                    match code.get(i) {
                        Some(b'(' | b'[') => round += 1,
                        Some(b')' | b']') => round = round.saturating_sub(1),
                        Some(b'{') if round == 0 => break,
                        Some(_) => {}
                        None => return Reach::Lost,
                    }
                    i += 1;
                }
                i = closing(code, i, b'{', b'}') + 1;
            }
            // an arm in braces takes no comma before the next one
            Some(_) if out > 0 && is_arm(code, i) => match block_end(code, i) {
                Some(end) => i = end,
                None => return Reach::Lost,
            },
            Some(_) | None => return Reach::Lost,
        }
    }
}

/// The name the statement that holds `hit` gives its value, when that
/// statement is a `let` whose value comes from `out` blocks in.
fn bound_as(code: &[u8], hit: usize, out: usize) -> Option<String> {
    let (mut i, mut depth, mut left) = (hit, 0usize, out);
    let start = loop {
        if i == 0 {
            return None;
        }
        i -= 1;
        match code[i] {
            b'}' | b')' | b']' => depth += 1,
            b'{' | b'(' | b'[' if depth > 0 => depth -= 1,
            b'{' if left > 0 => left -= 1,
            b'{' => break i + 1,
            b'(' | b'[' => return None,
            b';' if depth == 0 && left == 0 => break i + 1,
            _ => {}
        }
    };
    let head = String::from_utf8_lossy(&code[start..hit]).into_owned();
    let head = head.trim_start().strip_prefix("let")?;
    let head = head.strip_prefix(char::is_whitespace)?.trim_start();
    let head = head.strip_prefix("mut ").unwrap_or(head).trim_start();
    let name: String = head
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let after = head[name.len()..].trim_start();
    let assigned = after.starts_with('=') || after.starts_with(':');
    (assigned && !name.is_empty() && !name.starts_with('_')).then_some(name)
}

/// Whether a statement after `from`, in the same block, prints `name`.
fn later_printed(code: &[u8], from: usize, name: &str) -> bool {
    let (mut i, mut depth) = (from, 0usize);
    while i < code.len() {
        match code[i] {
            b'{' => depth += 1,
            b'}' if depth == 0 => return false,
            b'}' => depth -= 1,
            _ => {}
        }
        let whole = code[i..].starts_with(name.as_bytes())
            && !code.get(i + name.len()).is_some_and(|b| is_ident(*b))
            && !(i > 0 && (is_ident(code[i - 1]) || code[i - 1] == b'.'));
        if whole && matches!(reach(code, i + name.len()), Reach::Printed) {
            return true;
        }
        i += 1;
    }
    false
}

fn in_code(code: &[u8], name: &str) -> usize {
    let marker = format!("changes::{name}");
    let marker = marker.as_bytes();
    let mut printed = 0;
    for hit in 0..code.len() {
        if !code[hit..].starts_with(marker) {
            continue;
        }
        let built = skip_space(code, hit + marker.len());
        let builds = [&b".done("[..], b".read(", b".unread("];
        if !builds.iter().any(|b| from(code, built).starts_with(b)) {
            continue;
        }
        let counts = match reach(code, built) {
            Reach::Printed => true,
            Reach::Ended { out, end } => {
                bound_as(code, hit, out).is_some_and(|name| later_printed(code, end, &name))
            }
            Reach::Lost => false,
        };
        printed += usize::from(counts);
    }
    printed
}

/// One file of a made-up tree, and how many results it prints from `TAP`.
struct Fixture {
    what: &'static str,
    path: &'static str,
    text: &'static str,
    printed: usize,
}

const FIXTURES: [Fixture; 21] = [
    Fixture {
        what: "a result built and printed in one statement",
        path: "src/act/tap.rs",
        text: "fn f() { changes::TAP.done(device(), verified).noted().print(); }",
        printed: 1,
    },
    Fixture {
        what: "a result built on either side of a choice and printed after it",
        path: "src/act/key.rs",
        text: "fn f() { if back { changes::TAP.read(d, v) } else { changes::TAP.unread(d) }.print(); }",
        printed: 2,
    },
    Fixture {
        what: "a result kept under a name and printed through it",
        path: "src/act/fill.rs",
        text: "fn f() { let result = changes::TAP.done(d, v);\n match held { Some(h) => result.after(&h), None => result }.print(); }",
        printed: 1,
    },
    Fixture {
        what: "a result chosen into a name and printed through it",
        path: "src/act/chosen.rs",
        text: "fn f() { let result = if back { changes::TAP.read(d, v) } else { changes::TAP.unread(d) };\n result.print(); }",
        printed: 2,
    },
    Fixture {
        what: "a result built in arms that take no comma and printed after the match",
        path: "src/act/arms.rs",
        text: "fn f() { match k { A => { g(); changes::TAP.read(d, v) } B => changes::TAP.unread(d) }.print(); }",
        printed: 2,
    },
    Fixture {
        what: "a result kept under a name, added to and printed through it",
        path: "src/act/added.rs",
        text: "fn f() { let mut result = changes::TAP.done(d, v);\n if let Some(b) = before { result = result.before(&b); }\n result.print(); }",
        printed: 1,
    },
    Fixture {
        what: "a result that is the value of a match nothing prints",
        path: "src/act/l.rs",
        text: "fn f() { match k { A => changes::TAP.done(d, v), B => other }; other.print(); }",
        printed: 0,
    },
    Fixture {
        what: "a result that is the value of its function",
        path: "src/act/m.rs",
        text: "fn built() -> Outcome { changes::TAP.done(d, v) }\nfn f() { built().print(); }",
        printed: 0,
    },
    Fixture {
        what: "a comment after code",
        path: "src/act/a.rs",
        text: "fn f() { let x = 1; // changes::TAP.done(d, v).print();\n}",
        printed: 0,
    },
    Fixture {
        what: "a block comment",
        path: "src/act/b.rs",
        text: "fn f() { /* changes::TAP.done(d, v).print(); */ }",
        printed: 0,
    },
    Fixture {
        what: "a string",
        path: "src/act/c.rs",
        text: "fn f() { let s = \"changes::TAP.done(d, v).print();\"; }",
        printed: 0,
    },
    Fixture {
        what: "a raw string",
        path: "src/act/d.rs",
        text: "fn f() { let s = r#\"a \"quoted\" changes::TAP.done(d, v).print();\"#; }",
        printed: 0,
    },
    Fixture {
        what: "a test module in the file",
        path: "src/act/e.rs",
        text: "fn f() {}\n#[cfg(test)]\nmod tests {\n fn t() { changes::TAP.done(None, v).print(); }\n}",
        printed: 0,
    },
    Fixture {
        what: "a test function among the others",
        path: "src/act/g.rs",
        text: "#[cfg(test)]\nfn only_in_tests() { changes::TAP.done(None, v).print(); }\nfn f() {}",
        printed: 0,
    },
    Fixture {
        what: "a row read and something else printed",
        path: "src/act/h.rs",
        text: "fn f() { let v = changes::TAP.verb; other.print(); }",
        printed: 0,
    },
    Fixture {
        what: "a result built and dropped",
        path: "src/act/i.rs",
        text: "fn f() { let _ = changes::TAP.done(d, v); other.print(); }",
        printed: 0,
    },
    Fixture {
        what: "a result kept under a name and never printed",
        path: "src/act/j.rs",
        text: "fn f() { let kept = changes::TAP.done(d, v); drop(kept); other.print(); }",
        printed: 0,
    },
    Fixture {
        what: "a result handed to something else",
        path: "src/act/k.rs",
        text: "fn f() { keep(changes::TAP.done(d, v)); other.print(); }",
        printed: 0,
    },
    Fixture {
        what: "the result type's own file",
        path: "src/outcome/result.rs",
        text: "fn f() { changes::TAP.done(None, v).print(); }",
        printed: 0,
    },
    Fixture {
        what: "a file that declares its tests in another",
        path: "src/act.rs",
        text: "mod commands;\n#[cfg(test)]\npub(crate) mod tests;\nfn f() {}",
        printed: 0,
    },
    Fixture {
        what: "a file of tests declared by its parent",
        path: "src/act/tests.rs",
        text: "fn t() { changes::TAP.done(None, v).print(); }",
        printed: 0,
    },
];

/// Only a command's own code that builds a result and prints it counts:
/// the scan was satisfied by the result type's unit tests, which made five
/// commands that printed nothing look converted.
#[test]
fn only_a_result_that_is_printed_by_command_code_counts() {
    let root = Path::new("/made-up/src");
    let tree: Vec<(PathBuf, String)> = FIXTURES
        .iter()
        .map(|f| (Path::new("/made-up").join(f.path), f.text.to_string()))
        .collect();
    let mut wrong = Vec::new();
    for fixture in &FIXTURES {
        let alone: Vec<(PathBuf, String)> = tree
            .iter()
            .filter(|(path, _)| path.ends_with(fixture.path) || path.ends_with("src/act.rs"))
            .cloned()
            .collect();
        let counted = in_tree(root, &alone, "TAP");
        if counted != fixture.printed {
            wrong.push(format!(
                "{}: counted {counted}, prints {}",
                fixture.what, fixture.printed
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(FIXTURES.iter().filter(|f| f.printed == 0).count(), 15);
    assert_eq!(in_tree(root, &tree, "TAP"), 9);
    assert_eq!(in_tree(root, &tree, "TA"), 0, "a name is matched whole");
}
