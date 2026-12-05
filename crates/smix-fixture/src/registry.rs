use crate::apply::{extract_balanced_braces, normalize_ts_object_to_json, strip_ts_comments};
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// One fixture chip declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureDecl {
    /// a11y id of the chip to tap in the QA overlay. Serialized as
    /// `testID` (all-caps ID) to match the consumer-side registry
    /// convention.
    #[serde(rename = "testID")]
    pub test_id: String,
    /// Log signal the chip emits when seeding completes.
    pub signal: SignalMatcher,
    /// Timeout in milliseconds. Runtime awaits `signal` up to this.
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: u64,
}

/// Signal matcher (mirrors `smix_metro_log::SignalMatcher` at the wire
/// level).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalMatcher {
    pub regex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
}

/// Registry file shape.
#[derive(Debug, Deserialize)]
struct RegistryFile {
    #[serde(default)]
    #[allow(dead_code)]
    version: u32,
    fixtures: BTreeMap<String, FixtureDecl>,
}

/// Loaded registry.
#[derive(Clone, Debug)]
pub struct FixtureRegistry {
    fixtures: BTreeMap<String, FixtureDecl>,
}

#[derive(Debug, Error)]
pub enum RegistryError {
    #[error("read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("parse {path}: {detail}")]
    Malformed { path: String, detail: String },
    #[error("fixture not found: {id} (registered: {known:?})")]
    NotFound { id: String, known: Vec<String> },
}

impl FixtureRegistry {
    /// Load a registry file. Auto-detects format by extension:
    /// - `.json` → parsed as JSON
    /// - `.ts` / `.tsx` → lightweight TypeScript
    ///   `export const FIXTURES = { ... }` extractor (no swc / oxc
    ///   dep — handles the common documented shape)
    /// - anything else → try JSON first, then TS extractor as fallback
    pub fn load(path: &Path) -> Result<Self, RegistryError> {
        let text = std::fs::read_to_string(path).map_err(|source| RegistryError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase());
        match ext.as_deref() {
            Some("ts") | Some("tsx") => Self::load_from_ts_source(&text, path),
            Some("json") => Self::load_from_json(&text, path),
            _ => {
                // Try JSON first; fall back to TS extractor.
                Self::load_from_json(&text, path)
                    .or_else(|_| Self::load_from_ts_source(&text, path))
            }
        }
    }

    fn load_from_json(text: &str, path: &Path) -> Result<Self, RegistryError> {
        let file: RegistryFile =
            serde_json::from_str(text).map_err(|e| RegistryError::Malformed {
                path: path.display().to_string(),
                detail: e.to_string(),
            })?;
        Ok(Self {
            fixtures: file.fixtures,
        })
    }

    /// Lightweight TS `export const FIXTURES = {...}` extractor.
    /// Matches the documented shape:
    /// ```ts
    /// export const FIXTURES: Record<FixtureId, FixtureDecl> = {
    ///   'prime-search-history': {
    ///     testID: 'qa-chip-prime-search-history',
    ///     signal: { level: 'log', regex: /\[fixture\] .../ },
    ///     timeoutMs: 8000,
    ///   },
    ///   // ...
    /// }
    /// ```
    ///
    /// Strategy: find `= {` after `FIXTURES`, extract the balanced
    /// brace block, then normalize TS-isms to JSON5-ish before
    /// json parsing:
    /// - Convert single quotes to double quotes for keys/strings
    /// - Convert unquoted keys to quoted keys
    /// - Convert regex literals `/pattern/` to string `"pattern"`
    /// - Strip trailing commas
    /// - Strip line + block comments
    ///
    /// This handles the common case without pulling in a full TS
    /// parser. Consumers with exotic TS syntax should codegen JSON
    /// via the documented `gen-json.mjs` script.
    fn load_from_ts_source(text: &str, path: &Path) -> Result<Self, RegistryError> {
        // 1. Strip comments (line + block).
        let cleaned = strip_ts_comments(text);
        // 2. Find `FIXTURES` binding.
        let start = cleaned
            .find("FIXTURES")
            .ok_or_else(|| RegistryError::Malformed {
                path: path.display().to_string(),
                detail: "no `FIXTURES` binding found; use JSON registry or codegen".into(),
            })?;
        let after = &cleaned[start..];
        // 3. Find first `{` after `= `.
        let eq = after.find('=').ok_or_else(|| RegistryError::Malformed {
            path: path.display().to_string(),
            detail: "no `=` after FIXTURES binding".into(),
        })?;
        let brace_start = after[eq..]
            .find('{')
            .ok_or_else(|| RegistryError::Malformed {
                path: path.display().to_string(),
                detail: "no `{` in FIXTURES value".into(),
            })?
            + eq;
        let object_lit = extract_balanced_braces(&after[brace_start..]).ok_or_else(|| {
            RegistryError::Malformed {
                path: path.display().to_string(),
                detail: "unbalanced braces in FIXTURES value".into(),
            }
        })?;
        // 4. TS → JSON-ish massage.
        let json_ish = normalize_ts_object_to_json(&object_lit);
        // 5. Parse. Expected result: { "prime-search-history": {...}, ... }
        let fixtures: BTreeMap<String, FixtureDecl> =
            serde_json::from_str(&json_ish).map_err(|e| RegistryError::Malformed {
                path: path.display().to_string(),
                detail: format!("TS-to-JSON parse: {e}; normalized text: {json_ish}"),
            })?;
        Ok(Self { fixtures })
    }

    pub fn get(&self, id: &str) -> Option<&FixtureDecl> {
        self.fixtures.get(id)
    }

    pub fn require(&self, id: &str) -> Result<&FixtureDecl, RegistryError> {
        self.get(id).ok_or_else(|| RegistryError::NotFound {
            id: id.to_string(),
            known: self.fixtures.keys().cloned().collect(),
        })
    }

    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.fixtures.keys()
    }

    /// Construct from an in-memory map. Test / library use — the CLI
    /// always goes through [`Self::load`].
    pub fn from_map(fixtures: BTreeMap<String, FixtureDecl>) -> Self {
        Self { fixtures }
    }
}
