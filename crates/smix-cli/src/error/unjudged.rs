//! How many places still turn a sentence into [`super::CliError::Other`],
//! whose failure prints `cause: "unknown"` because nothing at the place
//! says whose it is. The numbers only go down: a place that learns whose
//! failure it is builds `CliError::Failed` or a typed error instead.

use std::collections::BTreeMap;
use std::path::Path;

/// The command families and the source paths each owns; a file none of
/// them names belongs to `sim`.
const FAMILIES: [(&str, &[&str]); 7] = [
    ("runner", &["cmd/runner", "runner_"]),
    ("capsule", &["cmd/capsule"]),
    (
        "lease",
        &[
            "lease_cmd",
            "cmd/lease",
            "scope_lease",
            "device_lease",
            "device_in_use",
            "fence/",
        ],
    ),
    ("authoring", &["authoring/", "record_cmd", "cmd/yaml"]),
    ("run", &["cmd/run/"]),
    ("act", &["act.rs", "cmd/act.rs", "cmd/host_read_back/"]),
    (
        "machine",
        &[
            "cmd/machine",
            "cmd/diagnostic",
            "cmd/bench",
            "departures",
            "cmd/mod.rs",
        ],
    ),
];

fn family(path: &str) -> &'static str {
    FAMILIES
        .iter()
        .find(|(_, owns)| owns.iter().any(|prefix| path.starts_with(prefix)))
        .map_or("sim", |(name, _)| name)
}

fn count(dir: &Path, root: &Path, into: &mut BTreeMap<&'static str, usize>, files: &mut usize) {
    for entry in std::fs::read_dir(dir).expect("the source directory lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            count(&path, root, into, files);
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("under the root")
            .to_str()
            .expect("a utf-8 path")
            .to_string();
        // this file and the type's own speak of the variant, they build none
        if !relative.ends_with(".rs") || relative == "error.rs" || relative == "error/unjudged.rs" {
            continue;
        }
        *files += 1;
        let text = std::fs::read_to_string(&path).expect("a source file reads");
        let variant = ["CliError", "Other"].join("::");
        *into.entry(family(&relative)).or_default() += text.matches(&variant).count();
    }
}

#[test]
fn the_places_that_do_not_say_whose_failure_it_is_are_counted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut counted = BTreeMap::new();
    let mut files = 0;
    count(&root, &root, &mut counted, &mut files);
    assert!(files > 200, "only {files} source files were read");
    let expected = BTreeMap::from([
        ("act", 1),
        ("authoring", 28),
        ("capsule", 5),
        ("lease", 3),
        ("machine", 2),
        ("run", 8),
        // 42 where the two changes first met: a phone's screenshot through its
        // runner builds its sentence in runner_target/, not in the sim family
        ("runner", 42),
        // 97 since cmd/run.rs asks the error whose failure it is and names the variant no more
        ("sim", 97),
    ]);
    assert_eq!(counted, expected);
    // only ever smaller: a place judged leaves the count
    assert_eq!(counted.values().sum::<usize>(), 186);
}
