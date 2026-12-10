//! Made-up source files the scan is held to: what counts as a command
//! printing its result, and what does not.

use super::in_tree;
use std::path::{Path, PathBuf};

/// One file of a made-up tree, and how many results it prints from `TAP`.
struct Fixture {
    what: &'static str,
    path: &'static str,
    text: &'static str,
    printed: usize,
}

const FIXTURES: [Fixture; 28] = [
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
        what: "a result that is the value of a function its caller prints",
        path: "src/act/m.rs",
        text: "fn built() -> Outcome { changes::TAP.done(d, v) }\nfn f() { built().print(); }",
        printed: 1,
    },
    Fixture {
        what: "a result named, then handed back through two functions to the one that prints it",
        path: "src/act/n.rs",
        text: "fn inner() -> Outcome { let result = changes::TAP.done(d, v);\n match a { Some(a) => result.after(&a), None => result } }\npub async fn outer() -> Outcome { g(); inner() }\nfn f() { outer().await.print(); }",
        printed: 1,
    },
    Fixture {
        what: "a result named after a statement that is a block, and a method's value",
        path: "src/act/t.rs",
        text: "fn f() { if a { g(); } else { h(); }\n let result = changes::TAP.done(d, v);\n if on { result.after(&s) } else { result }.print(); }\nimpl S { fn made(self) -> Outcome { let result = changes::TAP.done(d, v);\n match a { Some(a) => result.after(&a), None => result } } }\nfn k() { s.made().print(); }",
        printed: 2,
    },
    Fixture {
        what: "a result that is the value of a function nobody prints",
        path: "src/act/o.rs",
        text: "fn built() -> Outcome { changes::TAP.done(d, v) }\nfn f() { let kept = built(); drop(kept); }",
        printed: 0,
    },
    Fixture {
        what: "a result that is the value of a function another file's function of the same name prints",
        path: "src/act/p.rs",
        text: "fn outer() -> Outcome { changes::TAP.done(d, v) }",
        printed: 0,
    },
    Fixture {
        what: "a result that is the value of a function that hands back something else",
        path: "src/act/q.rs",
        text: "fn built() -> Verified { changes::TAP.done(d, v).verified }\nfn f() { built().print(); }",
        printed: 0,
    },
    Fixture {
        what: "a result that is the value of a function, seen without the file that prints it",
        path: "src/act/r.rs",
        text: "pub fn made() -> Outcome { changes::TAP.done(d, v) }",
        printed: 0,
    },
    Fixture {
        what: "a file that prints what another file's function hands back, naming that file",
        path: "src/act/s.rs",
        text: "fn f() { r::made().print(); }",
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
    assert_eq!(FIXTURES.iter().filter(|f| f.printed == 0).count(), 19);
    assert_eq!(in_tree(root, &tree, "TAP"), 14);
    assert_eq!(in_tree(root, &tree, "TA"), 0, "a name is matched whole");
}
