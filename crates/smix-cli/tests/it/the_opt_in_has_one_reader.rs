//! A phone's opt-in is one answer, worked out in one place over every row it
//! has. A row's own record is written and read only where this table says,
//! each place for its reason: one that reads a row and calls it the answer
//! opens a phone another name of which is closed.

use std::collections::BTreeMap;
use std::path::Path;

const REGISTRY: &str = "smix-simctl/src/registry";

/// A file, how many lines of it, and what they are for.
type Place = (&'static str, usize, &'static str);

/// What is looked for, and where it may be.
const PLACES: [(&str, &[Place]); 5] = [
    (
        "destructive_opt_in",
        &[
            (
                "smix-cli/src/cmd/sim_registry.rs",
                2,
                "a registration, which records none",
            ),
            (
                "smix-cli/src/register_emulator.rs",
                1,
                "a registration, which records none",
            ),
            ("smix-simctl/src/registry.rs", 1, "the field"),
            (
                "smix-simctl/src/registry/books.rs",
                1,
                "a checkout's book that refuses",
            ),
            (
                "smix-simctl/src/registry/consent.rs",
                2,
                "the reader; a row arriving takes its answer",
            ),
            (
                "smix-simctl/src/registry/fold.rs",
                6,
                "a virtual device's record and the consent each source book contributed",
            ),
            (
                "smix-simctl/src/registry/import.rs",
                2,
                "a row arriving from the file; what the file says",
            ),
            (
                "smix-simctl/src/registry/migrate.rs",
                2,
                "two books of a checkout's merged",
            ),
            (
                "smix-simctl/src/registry/opt_in.rs",
                3,
                "the grant and the revoke",
            ),
            (
                "smix-simctl/src/registry/write.rs",
                1,
                "a registration takes the device's answer",
            ),
        ],
    ),
    (
        "destructiveOptIn",
        &[
            (
                "smix-cli/src/sim_list/registered.rs",
                1,
                "the listing, from the one reader",
            ),
            (
                "smix-simctl/src/registry.rs",
                1,
                "the field's name in the registry",
            ),
            (
                "smix-simctl/src/registry/import.rs",
                1,
                "a row arriving from the file",
            ),
        ],
    ),
    (
        // what is written down, read without deciding: a caller that took
        // it for the answer would open a phone `consent` refuses
        "recorded_opt_in(",
        &[
            (
                "smix-cli/src/destructive_consent.rs",
                1,
                "what a simulator's or an emulator's listing shows; a phone goes to consent",
            ),
            (
                "smix-cli/src/registry_said.rs",
                1,
                "the read back of a revoke: any name still carrying it",
            ),
            ("smix-simctl/src/registry/consent.rs", 1, "the definition"),
        ],
    ),
    (
        "RowOptIn::of(",
        &[(
            "smix-simctl/src/registry/opt_in.rs",
            1,
            "the grant and the revoke",
        )],
    ),
    (
        "DeviceClass {",
        &[
            (
                "smix-lease/src/guards.rs",
                1,
                "the type, which has no opt-in",
            ),
            (
                "smix-target/src/address.rs",
                1,
                "whether a name may be addressed",
            ),
        ],
    ),
];

/// The lines of `source` that are code a build ships: no comment, and
/// nothing of the test module at its end.
fn shipped(source: &str) -> impl Iterator<Item = &str> {
    let source = source
        .rsplit_once("\n#[cfg(test)]\nmod tests {\n")
        .filter(|(_, tests)| {
            let mut lines = tests.lines();
            lines.find(|line| *line == "}").is_some() && lines.all(|line| line.trim().is_empty())
        })
        .map_or(source, |(production, _)| production);
    source.lines().filter(|l| !l.trim_start().starts_with("//"))
}

#[test]
fn production_after_an_inline_test_module_is_counted() {
    let middle = "earlier();\n#[cfg(test)]\nmod tests {\n}\nlater();\n";
    assert!(shipped(middle).any(|line| line == "later();"));
    let last = "earlier();\n#[cfg(test)]\nmod tests {\n    test();\n}\n";
    assert_eq!(shipped(last).collect::<Vec<_>>(), ["earlier();"]);
}

fn is_test(file: &Path) -> bool {
    let name = file.file_name().and_then(|n| n.to_str()).expect("a name");
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || file.components().any(|c| c.as_os_str() == "tests")
}

#[test]
fn a_row_s_record_is_read_and_written_only_where_it_is_listed() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/");
    let mut found: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    let mut read = 0;
    for krate in std::fs::read_dir(crates).expect("crates/ is there") {
        let src = krate.expect("an entry").path().join("src");
        if !src.is_dir() {
            continue;
        }
        for (file, source) in super::source_tree::files(&src, "rs") {
            let file = Path::new(&file);
            if is_test(file.strip_prefix(crates).expect("under crates/")) {
                continue;
            }
            read += 1;
            let at = file.strip_prefix(crates).expect("under crates/");
            for (what, _) in PLACES {
                let lines = shipped(&source).filter(|l| l.contains(what)).count();
                if lines > 0 {
                    let at = at.display().to_string();
                    found.entry(what).or_default().insert(at, lines);
                }
            }
        }
    }
    assert!(read > 500, "only {read} files were read");
    for (what, places) in PLACES {
        let want: BTreeMap<String, usize> = places
            .iter()
            .map(|(file, lines, why)| {
                assert!(!why.is_empty());
                (file.to_string(), *lines)
            })
            .collect();
        assert_eq!(found[what], want, "{what}");
        // the sum too: a line moved within a listed file keeps its count,
        // and a second one anywhere changes this
        let lines = |m: &BTreeMap<String, usize>| m.values().sum::<usize>();
        assert_eq!(lines(&found[what]), lines(&want), "{what}");
    }
    // the one place that makes an `Allowed`
    let consent = crates.join(REGISTRY).join("consent.rs");
    let consent = std::fs::read_to_string(consent).expect("reads");
    let made = shipped(&consent).filter(|l| l.contains("Consent::Allowed(Allowed {"));
    assert_eq!(made.count(), 2);
    for value in [false, true] {
        let field = format!("physical_grant: {value}");
        assert_eq!(
            shipped(&consent)
                .filter(|line| line.contains(&field))
                .count(),
            1
        );
    }
}
