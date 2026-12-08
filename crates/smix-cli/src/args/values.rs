//! Values several commands read the same way.

/// `on` / `off` as a bool, in any case. Anything else is rejected at parse
/// time, naming both spellings — a value nobody recognises must not become
/// a default, which is how `stay-awake maybe` would quietly turn it off.
pub(crate) fn parse_on_off(s: &str) -> Result<bool, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        other => Err(format!("expected `on` or `off`, got `{other}`")),
    }
}

/// Parse `KEY=VAL` clap value, or a bare `KEY` whose value is this
/// process's own variable of that name, so a secret need not be on the
/// command line where every process on the machine can read it. KEY is
/// taken verbatim (caller / [`smix_simctl::compose_child_env`] adds
/// `SIMCTL_CHILD_` prefix); VAL may contain `=` characters (only the
/// first `=` splits).
pub(crate) fn parse_kv_pair(s: &str) -> Result<(String, String), String> {
    let Some((k, v)) = s.split_once('=') else {
        if s.is_empty() {
            return Err("expected `KEY=VALUE` or `KEY`, got nothing".into());
        }
        return std::env::var(s).map(|v| (s.to_string(), v)).map_err(|_| {
            format!("`{s}` takes its value from the environment, and `{s}` is not set there")
        });
    };
    if k.is_empty() {
        return Err(format!("empty KEY in `{s}`"));
    }
    Ok((k.to_string(), v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `on` and `off`, and nothing else. A value nobody recognises must
    /// not fall through to a default — `stay-awake maybe` turning it off
    /// is the shape this rejects, and `yes` is not a second way to say on.
    #[test]
    fn a_switch_takes_on_or_off_and_says_so() {
        assert_eq!(parse_on_off("on"), Ok(true));
        assert_eq!(parse_on_off("OFF"), Ok(false));
        for other in ["maybe", "yes", "true", "1"] {
            let err = parse_on_off(other).expect_err("not a state");
            assert!(err.contains("`on`"), "{err}");
            assert!(err.contains("`off`"), "{err}");
            assert!(err.contains(other), "says what it could not read: {err}");
        }
    }

    #[test]
    fn a_bare_key_takes_the_value_from_the_environment() {
        // PATH is set in every process that runs these tests
        let (k, v) = parse_kv_pair("PATH").expect("parse");
        assert_eq!(k, "PATH");
        assert_eq!(v, std::env::var("PATH").unwrap());
    }

    #[test]
    fn parse_kv_pair_allows_equals_in_value() {
        let (k, v) = parse_kv_pair("URL=http://h:9999/p=q&r=s").expect("parse");
        assert_eq!(k, "URL");
        assert_eq!(v, "http://h:9999/p=q&r=s");
    }
}
