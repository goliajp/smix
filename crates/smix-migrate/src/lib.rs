//! smix-migrate — static maestro→smix YAML codemod.
//!
//! # Why this crate exists
//!
//! `smix run` already accepts maestro-flavored yaml directly (smix is a
//! superset of maestro). Migration is not required for correctness. But
//! when a consumer commits their yaml flows for long-term maintenance,
//! they want:
//!
//! 1. **Canonical verb names** — grep for `- tap:` finds every tap, not
//!    a mix of `- tapOn:` (maestro) / `- tap:` (smix). Better code
//!    review, better tooling.
//! 2. **smix-native argument shapes** — e.g. `extendedWaitUntil.timeout`
//!    becomes `expect.timeoutMs`, aligning with smix's `expect` verb
//!    family.
//! 3. **Deprecated-verb removal** — maestro-only forms flagged
//!    (`WARN:` to stderr) so consumers can decide whether to hand-edit.
//!
//! # Scope
//!
//! - **Top-20 verb transforms** (list below in [`Migrator::default`])
//! - **Comment preservation** — line-based rewriter keeps copyright
//!   headers, audit-trail comments, and blank lines byte-identical.
//! - **Unrecognized verbs preserved verbatim** — e.g. `runScript`,
//!   `evalScript` — a `WARN:` per unknown verb, one line to stderr.
//! - **Library + CLI** — this crate exposes `Migrator` + `MigrateReport`;
//!   `smix migrate` in the CLI is a thin wrapper.
//!
//! # Design decisions
//!
//! The codemod operates on `serde_norway::Value` (loose YAML AST) for a
//! syntactic sanity check, then applies changes with a line-based
//! rewriter to preserve comments. We do NOT deserialize into a
//! strongly-typed maestro schema because:
//! - Preserving unknown / smix-native verbs verbatim is required
//! - We only touch the specific keys we care about (whitelist approach)
//! - Round-tripping through a typed schema would drop any field we
//!   don't know about, breaking already-smix-native yamls
//!
//! # Anti-goals
//!
//! - Not a linter (no correctness checks; malformed yaml surfaces as a
//!   parse error)
//! - Not a formatter (indentation / trailing spaces preserved verbatim)

use std::fmt;

use serde_norway::Value;
use thiserror::Error;

mod args;
mod verbs;
use verbs::default_rules;

/// Result of migrating one flow file.
#[derive(Clone, Debug, Default)]
pub struct MigrateReport {
    /// Verbs that were successfully renamed / restructured. Keys are
    /// original verb name; values are `smix-native` verb name.
    pub renamed: Vec<Rename>,
    /// Verbs the migrator does not recognize. They were left verbatim
    /// in the output. Consumers should see the `WARN:` line at the CLI
    /// layer.
    pub unknown_verbs: Vec<String>,
    /// Number of top-level steps in the flow — every step, not only the
    /// ones a rule matched.
    pub step_count: usize,
    /// Number of `runFlow` invocations discovered in the flow. Not
    /// migrated recursively (nested files are user's responsibility).
    pub subflow_refs: usize,
    /// Keys found inside selector mappings that v2's parser refuses.
    ///
    /// Migration used to end at verbs, so a flow carrying a selector key
    /// smix does not take (`enabled:` did, before smix took it) migrated
    /// cleanly, exited 0, and failed at parse time. Reported here so the
    /// CLI can warn while the user is still holding the file.
    pub unknown_selector_keys: Vec<String>,
    /// Keys the parser refuses by name, each with the parser's own sentence
    /// on what to write instead. Their names are in
    /// `unknown_selector_keys` too.
    pub refused_keys: Vec<RefusedKey>,
}

/// One key of the flow that the parser refuses by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedKey {
    /// Where the key sits: `header`, the verb as written, or `selector`
    /// for a selector nested inside a step.
    pub place: String,
    /// The key as written.
    pub key: String,
    /// The parser's sentence: why it is refused and what to write instead.
    pub why: &'static str,
}

impl fmt::Display for RefusedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: `{}`: {}", self.place, self.key, self.why)
    }
}

/// Collect selector-mapping keys the v2 parser will refuse.
///
/// Line-based, like the rest of this migrator: an indented `key:` under
/// a step is a candidate, and anything `smix_verbs::SELECTOR_KEYS` does
/// not list is reported. Reading the same list the parser reads is the
/// point — a second copy here would drift from the refusal it predicts.
fn scan_selector_keys(yaml: &str, report: &mut MigrateReport) {
    for line in yaml.lines() {
        let trimmed = line.trim_start();
        // Indented `key:` — a bare `- verb:` at step level is a verb,
        // handled by the verb pass.
        if trimmed.starts_with('-') || line.starts_with(|c: char| !c.is_whitespace()) {
            continue;
        }
        let Some((key, _)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        // Verb-level argument keys (`appId`, `commands`, `keys`, ...)
        // are not selector keys; only flag what looks like a selector
        // mapping member and is refused.
        if smix_verbs::SELECTOR_KEYS.contains(&key) || VERB_ARGUMENT_KEYS.contains(&key) {
            continue;
        }
        if !report.unknown_selector_keys.iter().any(|k| k == key) {
            report.unknown_selector_keys.push(key.to_string());
        }
    }
}

/// Keys that belong to a verb's own argument mapping rather than to a
/// selector, and so are not the parser's business to refuse here.
const VERB_ARGUMENT_KEYS: &[&str] = &[
    "appId",
    "app",
    "commands",
    "when",
    "visible",
    "notVisible",
    "keys",
    "bundleId",
    "clearState",
    "clearKeychain",
    "arguments",
    "launchArgs",
    "launchEnv",
    "link",
    "browser",
    "maxRetries",
    "times",
    "while",
    "whileNotVisible",
    "direction",
    "from",
    "to",
    "start",
    "end",
    "path",
    "file",
    "label",
    "value",
    "env",
    "tags",
    "state",
    "permissions",
    "speed",
    "latitude",
    "longitude",
    "url",
    "pattern",
    "timeoutMs",
    "logLinePattern",
    "nx",
    "ny",
    "dx",
    "dy",
    "anchor",
    "condition",
    "output",
    "prompt",
];

/// One verb rename recorded during a migration pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub from: &'static str,
    pub to: &'static str,
    /// 1-indexed step position where the rename was applied.
    pub step_index: usize,
}

impl fmt::Display for Rename {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "step #{}: {} → {}", self.step_index, self.from, self.to)
    }
}

#[derive(Debug, Error)]
pub enum MigrateError {
    #[error("failed to parse maestro yaml: {0}")]
    Parse(#[from] serde_norway::Error),
    #[error("failed to serialize smix yaml: {source}")]
    Serialize {
        #[source]
        source: serde_norway::Error,
    },
    #[error("input yaml has no top-level list (need `[header, steps...]` or `[steps...]`)")]
    Shape,
}

/// The migrator. Stateless by design — `run` is a pure fn of input.
///
/// Use [`Migrator::default`] for the standard transform table. Custom
/// consumers can construct with `Migrator::new(&[...])` to add / omit
/// rules for their yaml corpus (currently unused; opened for future
/// extension without wire-format changes).
#[derive(Clone, Debug)]
pub struct Migrator {
    rules: Vec<Rule>,
}

impl Default for Migrator {
    fn default() -> Self {
        Self {
            rules: default_rules(),
        }
    }
}

impl Migrator {
    /// Comment-preserving line-based codemod. Copyright headers, audit
    /// trails, and `# Reason:` blocks survive the migrate round-trip
    /// byte-identical.
    ///
    /// Strategy:
    /// - Iterate input line by line
    /// - Preserve comment / blank / doc-header lines verbatim
    /// - Detect step lines (`^\s*-\s+<verb>[:.]?`) and rewrite the
    ///   verb portion using [`smix_verbs::VERB_TABLE`]
    /// - Argument transforms (e.g. `timeout` → `timeoutMs`,
    ///   `max` → `maxRetries`) run against the arg mapping only when
    ///   the arg is inline on the same step line — for multi-line
    ///   mappings we scan following-indented lines
    pub fn migrate(&self, yaml: &str) -> Result<(String, MigrateReport), MigrateError> {
        // Light upfront parse gate: use serde_norway as a syntactic
        // sanity check. If yaml is malformed, surface Parse error early
        // so it never gets past migrate.
        {
            let de = serde_norway::Deserializer::from_str(yaml);
            for doc in de {
                let _: Value = serde_norway::with::singleton_map_recursive::deserialize(doc)?;
            }
        }
        let mut report = MigrateReport::default();
        let out = self.migrate_lines(yaml, &mut report);
        scan_selector_keys(yaml, &mut report);
        Ok((out, report))
    }
}

#[derive(Clone, Debug)]
struct Rule {
    from: &'static str,
    to: &'static str,
    /// What to write after the new verb when the old one carried its
    /// meaning in its name.
    ///
    /// maestro's `back` is smix's `pressKey: back` — rewriting the name
    /// alone emits a bare `pressKey`, which the parser rejects for want of
    /// a key to press. The argument is not in the source line to carry
    /// over; it was the verb.
    supplies_arg: Option<&'static str>,
}

#[cfg(test)]
mod tests;
