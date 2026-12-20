//! The `metroLog` block of `.smix/config.yaml`: where `smix run` reads a
//! Metro log from when the command line names no source, and which lines
//! `expectLogClean` lets pass.
//!
//! The block is read by the command that was typed. A run on another
//! machine, or one of several, is given what was read here on its command
//! line: the file is not there, or is another project's.

use std::path::Path;

const FILE: &str = ".smix/config.yaml";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct MetroLog {
    pub(crate) url: Option<String>,
    pub(crate) allowlist: Vec<String>,
    from_file: bool,
}

impl MetroLog {
    /// The flags, and the file of the project this command runs in for what
    /// they leave out. `Err` is the sentence the command is refused with.
    pub(crate) fn resolve(url: Option<String>, allowlist: Vec<String>) -> Result<Self, String> {
        let here = std::env::current_dir().ok();
        let root = here.and_then(|cwd| smix_capsule::runner::workspace_root(&cwd));
        let file = match root {
            Some(root) => read(&root.join(FILE))?,
            None => Self::default(),
        };
        Ok(file.under(url, allowlist))
    }

    fn under(self, url: Option<String>, allowlist: Vec<String>) -> Self {
        Self {
            from_file: url.is_none() && self.url.is_some(),
            url: url.or(self.url),
            allowlist: if allowlist.is_empty() {
                self.allowlist
            } else {
                allowlist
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

    /// The flags that give another run the same.
    pub(crate) fn flags(&self) -> Vec<String> {
        let url = self.url.iter().map(|u| format!("--metro-log-url={u}"));
        let allowed = self.allowlist.iter();
        url.chain(allowed.map(|p| format!("--metro-log-allow={p}")))
            .collect()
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
        let alone = file.clone().under(None, vec![]);
        assert_eq!(alone.url.as_deref(), Some("ws://file/hot"));
        assert_eq!(alone.named(), "metroLog.url of .smix/config.yaml");
        assert_eq!(
            alone.flags(),
            [
                "--metro-log-url=ws://file/hot",
                "--metro-log-allow=^noise",
                "--metro-log-allow=b c"
            ]
        );
        let flagged = file.under(Some("-".into()), vec!["x".into()]);
        assert_eq!(flagged.url.as_deref(), Some("-"));
        assert_eq!(flagged.allowlist, ["x"]);
        assert_eq!(flagged.named(), "--metro-log-url");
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
