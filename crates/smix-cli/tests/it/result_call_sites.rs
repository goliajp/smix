//! Where a command prints its result: the places under a source tree that
//! build a result from one of the table's constants and print it.

use super::source_tree;
use std::path::{Path, PathBuf};

/// How many places under `root` build a result from the constant `name`
/// and print it.
pub fn in_tree(root: &Path, src: &[(PathBuf, String)], name: &str) -> usize {
    src.iter()
        .filter(|(path, _)| path.strip_prefix(root).is_ok())
        .filter(|(path, _)| !path.ends_with("outcome/changes.rs"))
        .map(|(_, text)| in_text(text, name))
        .sum()
}

fn in_text(text: &str, name: &str) -> usize {
    let marker = format!("changes::{name}");
    let code = source_tree::code_only(text);
    code.match_indices(&marker)
        .filter(|(at, _)| code[at + marker.len()..].trim_start().starts_with('.'))
        .count()
}

/// One file of a made-up tree, and how many results it prints from `TAP`.
struct Fixture {
    what: &'static str,
    path: &'static str,
    text: &'static str,
    printed: usize,
}

const FIXTURES: [Fixture; 17] = [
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
    assert_eq!(FIXTURES.iter().filter(|f| f.printed == 0).count(), 13);
    assert_eq!(in_tree(root, &tree, "TAP"), 6);
    assert_eq!(in_tree(root, &tree, "TA"), 0, "a name is matched whole");
}
