//! The `metroLog` block of `.smix/config.yaml`: where `smix run` reads a
//! Metro log from when the command line names no source, and which lines
//! `expectLogClean` lets pass.
//!
//! The block is read by the command that was typed. A run on another
//! machine, or one of several, is handed what was read here: the file is
//! not there, or is another project's. It goes by name, in [`HANDED`],
//! since a URL can hold a token and a command line is in the process list.

use std::path::Path;

const FILE: &str = ".smix/config.yaml";

/// Set by `smix run` for the runs it starts, and by nobody else.
pub(crate) const HANDED: &str = "SMIX_RUN_METRO_LOG";

#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct MetroLog {
    pub(crate) url: Option<String>,
    pub(crate) allowlist: Vec<String>,
    from_file: bool,
}

impl MetroLog {
    /// The flag, and for what it leaves out the file of the project this
    /// command runs in. A run started by another is handed what that one
    /// resolved and reads no file: the one it would find is the node's own
    /// checkout's, or the home directory's over ssh. `Err` is the sentence
    /// the command is refused with.
    pub(crate) fn resolve(flag: Option<String>) -> Result<Self, String> {
        let typed = Self {
            url: flag,
            ..Self::default()
        };
        if let Ok(text) = std::env::var(HANDED) {
            let handed = serde_json::from_str(&text).map_err(|e| format!("{HANDED}: {e}"))?;
            return Ok(typed.or(handed));
        }
        let here = std::env::current_dir().ok();
        let root = here.and_then(|cwd| smix_capsule::runner::workspace_root(&cwd));
        let file = match root {
            Some(root) => read(&root.join(FILE))?,
            None => Self::default(),
        };
        Ok(typed.or(file))
    }

    fn or(self, next: Self) -> Self {
        Self {
            from_file: if self.url.is_some() {
                self.from_file
            } else {
                next.from_file
            },
            url: self.url.or(next.url),
            allowlist: if self.allowlist.is_empty() {
                next.allowlist
            } else {
                self.allowlist
            },
        }
    }

    /// How a refusal names where the URL stands.
    pub(crate) fn named(&self) -> &'static str {
        if self.from_file {
            "metroLog.url of .smix/config.yaml"
        } else {
            "--metro-log-url"
        }
    }

    /// The variable that gives another run the same, also when that is
    /// nothing: without it that run would look for a file of its own.
    pub(crate) fn handed(&self) -> (String, std::ffi::OsString) {
        let text = serde_json::to_string(self).expect("strings and a flag are JSON");
        (HANDED.to_owned(), text.into())
    }
}

fn read(path: &Path) -> Result<MetroLog, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(MetroLog::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    of(&text).map_err(|why| format!("{}: {why}", path.display()))
}

fn of(text: &str) -> Result<MetroLog, String> {
    let file: serde_json::Value =
        serde_norway::from_str(text).map_err(|e| format!("not valid YAML: {e}"))?;
    let Some(block) = file.get("metroLog") else {
        return Ok(MetroLog::default());
    };
    let Some(block) = block.as_object() else {
        return Err(format!(
            "`metroLog` must be a mapping with `url` and `allowlist`, not {}",
            kind(block)
        ));
    };
    let mut out = MetroLog::default();
    for (key, value) in block {
        match key.as_str() {
            "url" => {
                let url = value.as_str().ok_or_else(|| {
                    format!("`metroLog.url` must be a string, not {}", kind(value))
                })?;
                out.url = Some(url.to_owned());
                out.from_file = true;
            }
            "allowlist" => out.allowlist = patterns(value)?,
            other => {
                return Err(format!(
                    "`metroLog.{other}` is not a key of it; it has `url` and `allowlist`"
                ));
            }
        }
    }
    Ok(out)
}

fn patterns(value: &serde_json::Value) -> Result<Vec<String>, String> {
    let Some(list) = value.as_array() else {
        return Err(format!(
            "`metroLog.allowlist` must be a list of regular expressions, not {}",
            kind(value)
        ));
    };
    list.iter()
        .enumerate()
        .map(|(at, one)| {
            let pattern = one.as_str().ok_or_else(|| {
                format!(
                    "`metroLog.allowlist[{at}]` must be a string, not {}",
                    kind(one)
                )
            })?;
            let tail = smix_metro_log::MetroLogTail::new();
            tail.set_allowlist(&[pattern.to_owned()])
                .map_err(|e| format!("`metroLog.allowlist[{at}]`: {e}"))?;
            Ok(pattern.to_owned())
        })
        .collect()
}

fn kind(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "empty",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "a list",
        serde_json::Value::Object(_) => "a mapping",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_is_read_and_a_flag_wins_over_it() {
        let text = "switches: { autoOcrFallback: true }\n\
                    metroLog:\n  url: ws://file/hot\n  allowlist: ['^noise', 'b c']\n";
        let file = of(text).unwrap();
        assert_eq!(file.url.as_deref(), Some("ws://file/hot"));
        assert_eq!(file.allowlist, ["^noise", "b c"]);
        assert_eq!(file.named(), "metroLog.url of .smix/config.yaml");
        let typed = MetroLog {
            url: Some("-".into()),
            ..MetroLog::default()
        };
        let both = typed.or(file.clone());
        assert_eq!(both.url.as_deref(), Some("-"));
        assert_eq!(both.allowlist, ["^noise", "b c"]);
        assert_eq!(both.named(), "--metro-log-url");
        // a run handed this says the same of where it stands
        let (_, text) = file.handed();
        let there: MetroLog = serde_json::from_str(text.to_str().unwrap()).unwrap();
        assert_eq!(there, file);
        for none in ["", "switches: {}\n", "# nothing\n"] {
            assert_eq!(of(none).unwrap(), MetroLog::default(), "{none:?}");
        }
    }

    #[test]
    fn what_the_block_cannot_hold_is_refused_by_name() {
        let rows = [
            (
                "metroLog: ws://x",
                "`metroLog` must be a mapping with `url` and `allowlist`, not a string",
            ),
            (
                "metroLog:",
                "`metroLog` must be a mapping with `url` and `allowlist`, not empty",
            ),
            (
                "metroLog: { uri: x }",
                "`metroLog.uri` is not a key of it; it has `url` and `allowlist`",
            ),
            (
                "metroLog: { url: 8081 }",
                "`metroLog.url` must be a string, not a number",
            ),
            (
                "metroLog: { allowlist: x }",
                "`metroLog.allowlist` must be a list of regular expressions, not a string",
            ),
            (
                "metroLog: { allowlist: [a, 1] }",
                "`metroLog.allowlist[1]` must be a string, not a number",
            ),
        ];
        for (text, said) in rows {
            assert_eq!(of(text).unwrap_err(), said, "{text}");
        }
        let broken = of("metroLog: { allowlist: ['('] }").unwrap_err();
        assert!(broken.starts_with("`metroLog.allowlist[0]`: "), "{broken}");
        assert!(of("a: [").unwrap_err().starts_with("not valid YAML: "));
    }
}
