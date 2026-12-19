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

/// A runner's port, typed or read from `SMIX_RUNNER_PORT`. 0 asks a socket
/// to pick a port and names no runner.
pub(crate) fn parse_runner_port(s: &str) -> Result<u16, String> {
    match s.trim().parse::<u16>() {
        Ok(port) if port != 0 => Ok(port),
        Ok(_) | Err(_) => Err(format!(
            "{s} is not a runner port: give one from 1 to 65535"
        )),
    }
}

/// A text of the command line that can be a secret: `{:?}` says that one was
/// given and not which.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Unsaid(pub(crate) String);

impl std::fmt::Debug for Unsaid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("..")
    }
}

impl From<String> for Unsaid {
    fn from(text: String) -> Self {
        Unsaid(text)
    }
}

/// Parse `KEY=VAL` clap value, or a bare `KEY` whose value is this
/// process's own variable of that name, so a secret need not be on the
/// command line where every process on the machine can read it. KEY is
/// taken verbatim (caller / [`smix_simctl::compose_child_env`] adds
/// `SIMCTL_CHILD_` prefix); VAL may contain `=` characters (only the
/// first `=` splits).
pub(crate) fn parse_kv_pair(s: &str) -> Result<(String, Unsaid), String> {
    let Some((k, v)) = s.split_once('=') else {
        if s.is_empty() {
            return Err("expected `KEY=VALUE` or `KEY`, got nothing".into());
        }
        return std::env::var(s)
            .map(|v| (s.to_string(), Unsaid(v)))
            .map_err(|_| {
                format!("`{s}` takes its value from the environment, and `{s}` is not set there")
            });
    };
    if k.is_empty() {
        return Err(format!("empty KEY in `{s}`"));
    }
    Ok((k.to_string(), Unsaid(v.to_string())))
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

    fn refusal(line: &[&str]) -> String {
        crate::args::parsed::cli(std::iter::once("smix").chain(line.iter().copied()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "accepted".to_string())
    }

    fn commands_with<'a>(
        cmd: &'a clap::Command,
        long: &str,
        path: &[&'a str],
        out: &mut Vec<Vec<&'a str>>,
    ) {
        if cmd.get_arguments().any(|a| a.get_long() == Some(long)) {
            out.push(path.to_vec());
        }
        for sub in cmd.get_subcommands() {
            let mut next = path.to_vec();
            next.push(sub.get_name());
            commands_with(sub, long, &next, out);
        }
    }

    /// Port 0 is "pick one for me" to a socket and names no runner. The
    /// variable goes through the flag's own parser, so one refusal covers
    /// a port typed and a port exported.
    #[test]
    fn every_runner_port_refuses_zero_in_the_same_words() {
        use clap::CommandFactory;
        let cmd = crate::Cli::command();
        let mut paths = Vec::new();
        commands_with(&cmd, "runner-port", &[], &mut paths);
        let mut wrong = Vec::new();
        for path in &paths {
            let mut line = path.clone();
            line.extend(["--runner-port", "0"]);
            let said = refusal(&line);
            // the placeholder after the flag is the field's name, which differs
            if !(said.contains("'--runner-port <")
                && said.contains(">': 0 is not a runner port: give one from 1 to 65535"))
            {
                let first = said.lines().next().unwrap_or_default();
                wrong.push(format!("smix {}: {first}", path.join(" ")));
            }
        }
        assert!(
            wrong.is_empty(),
            "of {} commands with --runner-port, these do not refuse 0 by name:\n{}",
            paths.len(),
            wrong.join("\n")
        );
        assert_eq!(paths.len(), 38, "commands with --runner-port");
    }

    /// `true`, `yes` and `1` were accepted by some switches in 26. Each is
    /// refused now, by a sentence that names the flag and both states.
    #[test]
    fn a_switch_given_an_old_value_is_refused_naming_the_flag_and_both_states() {
        use clap::CommandFactory;
        let cmd = crate::Cli::command();
        let accessibility = cmd
            .find_subcommand("sim")
            .and_then(|sim| sim.find_subcommand("accessibility"))
            .expect("smix sim accessibility");
        let switches: Vec<String> = accessibility
            .get_arguments()
            .filter(|a| !["device", "text_size", "json"].contains(&a.get_id().as_str()))
            .filter_map(|a| a.get_long())
            .map(|long| format!("--{long}"))
            .collect();
        assert_eq!(switches.len(), 6, "{switches:?}");
        let mut lines: Vec<(Vec<&str>, &str)> = switches
            .iter()
            .map(|s| {
                (
                    vec!["sim", "accessibility", "--device", "d", s.as_str()],
                    s.as_str(),
                )
            })
            .collect();
        lines.push((
            vec!["sim", "keyboard", "--device", "d", "--full-access"],
            "--full-access",
        ));
        lines.push((vec!["sim", "stay-awake", "--device", "d"], "<STATE>"));
        let mut checked = 0usize;
        for (line, flag) in &lines {
            for old in ["true", "yes", "1"] {
                let mut line = line.clone();
                line.push(old);
                let said = refusal(&line);
                assert!(
                    said.contains(flag) && said.contains("`on`") && said.contains("`off`"),
                    "smix {}: {said}",
                    line.join(" ")
                );
                assert!(said.contains(&format!("got `{old}`")), "{said}");
                checked += 1;
            }
        }
        assert_eq!(checked, 24);
    }

    #[test]
    fn a_bare_key_takes_the_value_from_the_environment() {
        // PATH is set in every process that runs these tests
        let (k, v) = parse_kv_pair("PATH").expect("parse");
        assert_eq!(k, "PATH");
        assert_eq!(v.0, std::env::var("PATH").unwrap());
    }

    #[test]
    fn parse_kv_pair_allows_equals_in_value() {
        let (k, v) = parse_kv_pair("URL=http://h:9999/p=q&r=s").expect("parse");
        assert_eq!(k, "URL");
        assert_eq!(v.0, "http://h:9999/p=q&r=s");
    }

    /// Each command line that takes a text to type, a PIN or a variable's
    /// value, with what its parsed form still says.
    #[test]
    fn a_parsed_command_line_printed_for_debugging_says_no_secret() {
        let cases: [(&[&str], &[&str]); 5] = [
            (
                &[
                    "fill",
                    "id:pw",
                    "--text",
                    "hunter2",
                    "--reads",
                    "hunter2",
                    "--set-text",
                ],
                &[
                    "Fill",
                    "id:pw",
                    "text: Some(",
                    "reads: Some(",
                    "set_text: true",
                ],
            ),
            (
                &["fill", "id:pw", "--text-env", "E2E_PW"],
                &["text: None", "E2E_PW", "reads: None"],
            ),
            (
                &["run", "login.yaml", "--env", "E2E_PW=hunter2"],
                &["Run", "login.yaml", "E2E_PW"],
            ),
            (
                &[
                    "sim",
                    "boot",
                    "--device",
                    "sim-a",
                    "--unlock-pin",
                    "hunter2",
                ],
                &["Boot", "sim-a", "unlock_pin: Some("],
            ),
            (
                &[
                    "sim",
                    "launch",
                    "--device",
                    "sim-a",
                    "--app",
                    "com.t",
                    "--child-env",
                    "E2E_PW=hunter2",
                ],
                &["Launch", "sim-a", "com.t", "E2E_PW"],
            ),
        ];
        for (line, others) in cases {
            let cli = crate::args::parsed::cli(std::iter::once("smix").chain(line.iter().copied()))
                .unwrap_or_else(|e| panic!("{line:?}: {e}"));
            let said = format!("{cli:?}");
            assert!(!said.contains("hunter2"), "{said}");
            for other in others {
                assert!(said.contains(other), "{other} is missing: {said}");
            }
        }
    }
}
