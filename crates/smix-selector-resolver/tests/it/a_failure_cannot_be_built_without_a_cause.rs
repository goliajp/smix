//! A failure cannot be built without saying whose it is.
//!
//! The compiler holds a struct literal to naming every field, so the ways
//! round it are few: a `Default` on the init, the failure or the cause; a
//! constructor that makes up the cause it was not given; and a base other
//! than `FailureInit::caused_by` to spread the remaining fields from. Each
//! is looked for in the source, the last in every crate.
//!
//! What a reading of the source does not see: a literal a macro writes; a
//! function that takes a cause and builds with another; a failure whose
//! public `cause` is assigned after it was built; a failure read from JSON,
//! which carries whatever cause the JSON stated. Whether the cause given
//! was looked for or only taken from the code is counted where
//! `usual_cause` is.

use crate::workspace_sources::{Source, closing, enclosing_fn, mentions, production};

const HOME: &str = "smix-selector-resolver/src/failure/mod.rs";
const CAUSE_HOME: &str = "smix-error/src/cause.rs";

fn squeezed(s: &str) -> String {
    s.split_whitespace().collect()
}

/// The code just before `at`, without its whitespace.
fn before(code: &str, at: usize) -> String {
    squeezed(&code[at.saturating_sub(120)..at])
}

fn source<'a>(sources: &'a [Source], rel: &str) -> &'a Source {
    sources
        .iter()
        .find(|s| s.rel == rel)
        .unwrap_or_else(|| panic!("{rel} is not among the production sources"))
}

/// What is written on the item declared at `at`, ahead of it.
fn attributes(code: &str, at: usize) -> &str {
    let from = code[..at].rfind(['}', ';']).map_or(0, |n| n + 1);
    &code[from..at]
}

/// The pieces of a bracket's inside between its top-level commas.
fn top_level(inside: &str) -> Vec<&str> {
    let (mut depth, mut from, mut pieces) = (0usize, 0, Vec::new());
    for (i, b) in inside.bytes().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                pieces.push(&inside[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    pieces.push(&inside[from..]);
    pieces
}

#[test]
fn neither_the_init_nor_the_failure_nor_the_cause_has_a_default() {
    let sources = production();
    let mut problems = Vec::new();
    let mut declared = 0;
    for (rel, declaration, a_struct) in [
        (HOME, "pub struct FailureInit {", true),
        (HOME, "pub struct ExpectationFailure {", true),
        (CAUSE_HOME, "pub enum Cause {", false),
    ] {
        let file = source(&sources, rel);
        let at = file.code.find(declaration).expect(declaration);
        declared += 1;
        if attributes(&file.code, at).contains("Default") {
            problems.push(format!("`{declaration}` derives Default"));
        }
        let open = at + declaration.len() - 1;
        let body = &file.code[open..closing(&file.code, open)];
        if body.contains("#[default]") {
            problems.push(format!("`{declaration}` marks a default variant"));
        }
        if !a_struct {
            continue;
        }
        let Some(field) = body.find("    pub cause: Cause,\n") else {
            problems.push(format!("`{declaration}` has no `pub cause: Cause`"));
            continue;
        };
        let written_on_it =
            &body[body[..field].rfind([',', '{']).expect("a field before") + 1..field];
        if !written_on_it.trim().is_empty() {
            problems.push(format!(
                "`{declaration}`: the cause carries `{}`; a serde default would fill it in",
                written_on_it.trim()
            ));
        }
    }
    let mut seen = 0;
    for file in &sources {
        for word in ["FailureInit", "ExpectationFailure", "Cause"] {
            for at in mentions(&file.code, word) {
                seen += 1;
                if before(&file.code, at).ends_with("Defaultfor") {
                    problems.push(format!(
                        "{}:{}: Default is implemented for {word}",
                        file.rel,
                        file.line(at)
                    ));
                }
            }
        }
    }
    assert_eq!(
        problems,
        Vec::<String>::new(),
        "a failure, its init or its cause can be had by default"
    );
    assert_eq!(declared, 3, "the three declarations read");
    assert!(
        seen > 500,
        "{seen} mentions read, too few to be the workspace"
    );
}

/// One function in an `impl` of the init or the failure that returns
/// either: what it is, and whether it starts from a cause.
fn constructors(file: &Source, problems: &mut Vec<String>) -> (usize, usize) {
    let (mut given, mut from_itself) = (0, 0);
    for word in ["FailureInit", "ExpectationFailure"] {
        for at in mentions(&file.code, word) {
            let lead = before(&file.code, at);
            let after = file.code[at + word.len()..].trim_start();
            if !(after.starts_with('{') && (lead.ends_with("impl") || lead.ends_with("for"))) {
                continue;
            }
            let open = at + file.code[at..].find('{').expect("the block");
            let end = closing(&file.code, open);
            for found in mentions(&file.code[open..end], "fn") {
                let start = open + found;
                let parameters = start + file.code[start..].find('(').expect("parameters");
                let parameters_end = closing(&file.code, parameters);
                let body = parameters_end
                    + file.code[parameters_end..]
                        .find(['{', ';'])
                        .expect("a body");
                let returned = &file.code[parameters_end..body];
                let makes_one = ["Self", "FailureInit", "ExpectationFailure"]
                    .iter()
                    .any(|w| !mentions(returned, w).is_empty());
                if !makes_one {
                    continue;
                }
                let taken = squeezed(&file.code[parameters + 1..parameters_end - 1]);
                let receiver = ["self", "mutself", "&self", "&mutself"]
                    .iter()
                    .any(|r| taken == *r || taken.starts_with(&format!("{r},")));
                if receiver {
                    from_itself += 1;
                } else if taken.contains(":Cause") || taken.contains(":FailureInit") {
                    given += 1;
                } else {
                    problems.push(format!(
                        "{}:{}: `{}` returns `{}` from `({taken})`: no cause, and no init that has one",
                        file.rel,
                        file.line(start),
                        file.code[start..parameters].trim(),
                        squeezed(returned).trim_start_matches("->"),
                    ));
                }
            }
        }
    }
    (given, from_itself)
}

#[test]
fn every_constructor_of_an_init_or_a_failure_is_given_a_cause() {
    let sources = production();
    let mut problems = Vec::new();
    let (mut given, mut from_itself) = (0, 0);
    for file in sources
        .iter()
        .filter(|s| s.rel.starts_with("smix-selector-resolver/"))
    {
        let (a, b) = constructors(file, &mut problems);
        given += a;
        from_itself += b;
    }
    assert_eq!(
        problems,
        Vec::<String>::new(),
        "an init or a failure made without a cause handed in"
    );
    // `caused_by(cause)` and `new(init)`; `with_screen`, `with_screen_from`,
    // `without_secret`, `without_typed`, `without_what_is_left` and
    // `sent_no_touch` change one that exists
    assert_eq!((given, from_itself), (2, 6));
}

/// Whether a literal's fields say whose failure it is: `Ok(true)` by
/// naming `cause`, `Ok(false)` by spreading `FailureInit::caused_by(…)`.
fn states_a_cause(inside: &str) -> Result<bool, String> {
    let fields: Vec<String> = top_level(inside).into_iter().map(squeezed).collect();
    if fields
        .iter()
        .any(|f| f == "cause" || f.starts_with("cause:"))
    {
        return Ok(true);
    }
    let Some(base) = fields.iter().find_map(|f| f.strip_prefix("..")) else {
        return Err("neither names `cause` nor spreads a base".to_string());
    };
    match base.split_once("FailureInit::caused_by(") {
        Some((path, _))
            if path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':') =>
        {
            Ok(false)
        }
        _ => Err(format!(
            "spreads `..{}`, which is not `FailureInit::caused_by(…)`",
            base.chars().take(60).collect::<String>()
        )),
    }
}

/// Every mention of the init in production code is one of a few shapes,
/// and each shape that builds one states a cause. Any other mention — a
/// return type, a binding's type, an alias, a trait implemented for it — is
/// where a base without a caller's cause could be made, so a person reads
/// it before it is allowed here.
#[test]
fn every_init_literal_states_a_cause_or_spreads_one_that_was_given() {
    let sources = production();
    let mut problems = Vec::new();
    let (mut named, mut spread, mut asked, mut imported) = (0, 0, 0, 0);
    let (mut declared, mut implemented, mut received, mut forwarded) = (0, 0, 0, 0);
    for file in &sources {
        let home = file.rel == HOME;
        for at in mentions(&file.code, "FailureInit") {
            let lead = before(&file.code, at);
            let after = file.code[at + "FailureInit".len()..].trim_start();
            let statement = &file.code[file.code[..at].rfind(';').map_or(0, |n| n + 1)..at];
            let in_a_use = statement.lines().any(|l| {
                let l = l.trim_start();
                ["use ", "pub use ", "pub(crate) use "]
                    .iter()
                    .any(|u| l.starts_with(u))
            });
            let mut odd = |why: &str| {
                problems.push(format!(
                    "{}:{}: in `{}`: {why}",
                    file.rel,
                    file.line(at),
                    enclosing_fn(&file.code, at)
                ));
            };
            if after.starts_with("::caused_by(") {
                asked += 1;
            } else if in_a_use && !after.starts_with("as ") {
                imported += 1;
            } else if home && after.starts_with('{') && lead.ends_with("struct") {
                declared += 1;
            } else if home && after.starts_with('{') && lead.ends_with("impl") {
                implemented += 1;
            } else if home && after.starts_with(')') && lead.ends_with("(init:") {
                received += 1;
            } else if file.rel == "smix-driver/src/focus_not_taken.rs"
                && enclosing_fn(&file.code, at) == "with_screen"
                && lead.ends_with("(init:")
                && after.starts_with(',')
            {
                forwarded += 1;
            } else if after.starts_with('{') && !lead.ends_with("->") && !lead.ends_with("for") {
                let open = at + file.code[at..].find('{').expect("the literal");
                let inside = &file.code[open + 1..closing(&file.code, open) - 1];
                match states_a_cause(inside) {
                    Ok(true) => named += 1,
                    Ok(false) => spread += 1,
                    Err(why) => odd(&format!("a literal that {why}")),
                }
            } else {
                odd("the init named where it is neither built from a cause nor imported");
            }
        }
    }
    assert_eq!(
        problems,
        Vec::<String>::new(),
        "an init that does not take its cause from `FailureInit::caused_by` or name it"
    );
    assert_eq!(
        (declared, implemented, received, forwarded),
        (1, 1, 1, 1),
        "the struct, its impl, its constructor, and the focus refusal that adds a screen"
    );
    // exact, so a walk that read nothing cannot pass; a literal added or
    // removed changes the second number
    // 182: the 181 counted when the cause was added, and the failure for a
    // tapped field that took no keyboard focus, which spreads `Unknown`
    // 184: one more when one look for every gesture's places replaced the
    // per-gesture loops, and the failure for a place read from a tree
    // without an app frame, which spreads `Unknown` as the per-driver
    // centre did
    // 183: one fewer when a place missed in the last pass is built where
    // the pass holds the tree it read, so no arm is left for a tree target
    // without one
    // 184: one more when a place typed into and not there became a failure
    // of its own
    // 178: eight unsupported-driver literals moved into one helper, and
    // waiting for an element to vanish gained one not-visible failure
    // 177: copy_text_from reuses the lookup failure on a miss
    // 167: eleven runner calls that built the same failure from a transport
    // error build it through one function
    // 169: a phone's frame taken by its runner fails with the runner's
    // reason or, with no runner, as the flow's
    // 170: an app still running after it was stopped is the device's
    // 172: a fill's reading that differs, and one that is unread, each
    // fail with the cause of an assertion that failed
    // 173: a focus refusal for a tap on something that does not take text
    // 174: a fill whose own clear lost the field, so nothing was typed
    // 173: the three failures of a place tap build through one function, and
    // a focus refusal for a name that does not tell its target gained one
    assert_eq!(
        (named, spread),
        // 174: a fill refused where its request left the name out; the selector
        // named what is no field, which is the flow's
        // 175: the same, refused before the tap for a language SDK
        // 176: an absence on a screen without the app is the device's
        // 177: an effect meant to go whose last look read no screen is the
        // device's, not an assertion that failed
        // 178: a change an app method read back otherwise is the cause the
        // read carried
        // 179: a flow app step read otherwise fails with the cause its read
        // carried, and a launch read otherwise in the MCP server is the
        // device's, while the moved report tests are counted where they are
        // 182: a tap by id seen and not hittable, or whose time past its bound
        // ran out, is the app's; one that ran out before any look was read is
        // the device's
        // 177: six refusals of a verb a system cannot do are built in one place
        // 176: the failures of an expression are built by two literals, not three
        // 177: a tap by id whose target was still moving is the app's
        // 178: clearing the data of an app the session was not opened for is the
        // caller's
        // 177: a run ended by something other than its steps fails in one place,
        // with the cause it is given
        // 179: an optional tap held back from an element that is covered or
        // moving is the app's; a click the device refused is nobody's known
        // 178: tapOn passes on the failure of the anchor it was given
        // 179: words read in several places name no one place to touch
        (1, 179),
        "literals that name the cause, and that spread it"
    );
    assert!(
        asked >= spread,
        "{asked} calls of `caused_by` under {spread} spreads"
    );
    assert!(imported > 0, "no import of the init was read");
}
