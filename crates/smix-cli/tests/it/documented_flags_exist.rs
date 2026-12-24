//! Every flag the guides tell a user to type must be a flag the CLI has.
//!
//! `smix runner up --soft --no-capture` was in the quickstart, the
//! cookbook, the MCP guide, the CLI reference and a run-script example.
//! Those two flags belong to `capsule up`; `runner up` has never
//! accepted them, so the first command the quickstart asks a new user to
//! run failed on the flag parse. Nothing connected the prose to the
//! parser, so five documents agreed with each other and none with the
//! code.
//!
//! This reads the guides, pulls out every `smix …` command they print,
//! and asks the binary itself: does that flag exist, and does that
//! subcommand accept a positional argument at all? `smix runner down
//! <udid>` shipped in the quickstart teardown step and fails with
//! "unexpected argument" — a flags-only check waves it through, which
//! is why this also counts positionals.

use super::a_command_as_typed::{commands_in, in_code_blocks, judged};
use super::one_name_per_meaning::leaves;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// The guides that show commands a reader is meant to type.
const GUIDES: &[(&str, &str)] = &[
    (
        "01-quickstart",
        include_str!("../../../../docs/ai-guide/01-quickstart.md"),
    ),
    (
        "05-cli",
        include_str!("../../../../docs/ai-guide/05-cli.md"),
    ),
    (
        "08-cookbook",
        include_str!("../../../../docs/ai-guide/08-cookbook.md"),
    ),
    (
        "11-mcp",
        include_str!("../../../../docs/ai-guide/11-mcp.md"),
    ),
];

/// `smix <path...> --help`, or None when that path is not a command.
/// The binary's own help IS the surface a reader is copying from, so
/// asking it is asking the same source they would.
///
/// Each path is asked once: one build prints one help, and the walks over
/// the whole surface ask for every path again.
pub(super) fn help_for(path: &[&str]) -> Option<String> {
    static READ: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());
    let key = path.join(" ");
    if let Some(help) = READ.lock().expect("the helps read").get(&key) {
        return help.clone();
    }
    let help = read_help(path);
    READ.lock()
        .expect("the helps read")
        .insert(key, help.clone());
    help
}

fn read_help(path: &[&str]) -> Option<String> {
    let out = super::the_smix_binary::smix()
        .args(path)
        .arg("--help")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn every_command_the_guides_print_matches_the_cli_surface() {
    let mut checked = 0usize;
    let mut bogus: Vec<String> = Vec::new();

    for (name, doc) in GUIDES {
        for command in commands_in(&in_code_blocks(doc)) {
            match judged(&command) {
                Ok(flags) => checked += flags,
                Err(wrong) => bogus.extend(wrong.iter().map(|w| format!("{name}: {w}"))),
            }
        }
    }

    assert!(
        checked >= 10,
        "extracted only {checked} flag usages from the guides — the \
         extraction stopped matching and this check would pass by \
         knowing nothing"
    );
    assert!(
        bogus.is_empty(),
        "the guides tell users to type flags the CLI does not have:\n  {}",
        bogus.join("\n  ")
    );
}

/// Repo-relative paths the guides tell a reader to open or run must
/// exist. `flows/00_smoke.yaml` sat in the quickstart's "run a flow"
/// step for its whole life; the repo's example has always been
/// `examples/hello.yaml`, so the one command the page builds up to
/// pointed at nothing.
#[test]
fn every_repo_path_the_guides_name_exists() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    // Directories that exist in the repo — a token starting with one of
    // these is a path claim, not prose.
    const ROOTS: &[&str] = &[
        "examples/",
        "flows/",
        "docs/",
        "crates/",
        "scripts/",
        "swift-bridge/",
        "android-runner/",
        "npm/",
        "web/",
        "dashboard/",
    ];

    // The path check reads a wider corpus than the flag check: README
    // and the reference guides cite repo files too, and more corpus is
    // what keeps the extraction floor meaningful.
    const PATH_DOCS: &[(&str, &str)] = &[
        ("README", include_str!("../../../../README.md")),
        (
            "03-selectors",
            include_str!("../../../../docs/ai-guide/03-selectors.md"),
        ),
        (
            "07-errors",
            include_str!("../../../../docs/ai-guide/07-errors.md"),
        ),
        (
            "09-sessions",
            include_str!("../../../../docs/ai-guide/09-sessions.md"),
        ),
    ];
    let mut checked = 0usize;
    let mut missing: Vec<String> = Vec::new();
    for (name, doc) in GUIDES.iter().chain(PATH_DOCS) {
        for raw in doc.split(|c: char| c.is_whitespace() || c == '`' || c == '(' || c == ')') {
            let tok = raw.trim_matches(|c: char| matches!(c, ',' | '.' | ':' | ';' | '"' | '\''));
            if tok.contains('<') || tok.contains('*') || tok.contains('$') {
                continue; // placeholder, not a path
            }
            if !ROOTS.iter().any(|r| tok.starts_with(r)) {
                continue;
            }
            // Only claims that name a file (have an extension).
            if !tok.rsplit('/').next().is_some_and(|f| f.contains('.')) {
                continue;
            }
            // Build artifacts are outputs of a command the same guide
            // gives; they exist after that command runs, not in a fresh
            // checkout. Demanding them tracked would fail every CI run
            // — which is exactly how this arm was added: the gate's
            // first CI run flagged the gradle APK path the Android
            // section correctly documents as a build product.
            if tok
                .split('/')
                .any(|seg| matches!(seg, "build" | "target" | "dist" | "outputs"))
            {
                continue;
            }
            // A link may carry a fragment. Checking the whole string as
            // a path would reject every anchored link in the docs, so
            // the fragment is split off — and then held to its own
            // standard rather than waved through, because a link into a
            // heading that no longer exists lands the reader at the top
            // of a page wondering what they were sent to see.
            let (path, anchor) = match tok.split_once('#') {
                Some((p, a)) => (p, Some(a)),
                None => (tok, None),
            };
            checked += 1;
            if !root.join(path).exists() {
                missing.push(format!("{name}: {tok}"));
                continue;
            }
            if let Some(anchor) = anchor
                && let Ok(body) = std::fs::read_to_string(root.join(path))
            {
                // GitHub's rule, narrowly: lower-case, spaces to
                // hyphens, drop everything else.
                let has = body.lines().filter(|l| l.starts_with('#')).any(|l| {
                    let text = l.trim_start_matches('#').trim().to_lowercase();
                    let slug: String = text
                        .chars()
                        .filter_map(|c| match c {
                            ' ' => Some('-'),
                            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
                            _ => None,
                        })
                        .collect();
                    slug == anchor.to_lowercase()
                });
                if !has {
                    missing.push(format!("{name}: {tok} (no such heading)"));
                }
            }
        }
    }

    assert!(
        checked >= 3,
        "found only {checked} repo paths in the guides — the extraction \
         stopped matching and this check would pass by knowing nothing. \
         (The guides cite few in-repo files; 3 is the floor observed \
         when this was written, not a target.)"
    );
    assert!(
        missing.is_empty(),
        "the guides name repo files that do not exist:\n  {}",
        missing.join("\n  ")
    );
}

/// Every command the binary offers has its section in the command
/// reference, and the page has no section for a command that is gone.
#[test]
fn every_command_the_cli_offers_is_in_the_reference() {
    const REFERENCE: &str = include_str!("../../../../docs/ai-guide/cli-reference.md");
    let mut written: Vec<&str> = REFERENCE
        .lines()
        .filter_map(|l| l.strip_prefix("### `smix ")?.strip_suffix('`'))
        .collect();
    written.sort_unstable();
    let mut offered: Vec<String> = leaves().iter().map(|(path, _)| path.join(" ")).collect();
    offered.sort_unstable();
    assert_eq!(offered.len(), 101);
    assert_eq!(written, offered);
}
