//! What `smix fill` types is never said back: not on success, not in a
//! refusal, and not when its own command line is wrong.

use crate::{Cli, Cmd, RunnerAction, legacy};
use clap::{CommandFactory, FromArgMatches, parser::ValueSource};

mod selector_flags;

/// Flags of `smix fill` whose value is not what is typed.
const SAFE_VALUES: &[&str] = &["--device", "--runner-port", "--platform"];

/// The command line of `smix` with its help completed.
pub(crate) fn command_line() -> clap::Command {
    let cli = crate::outcome::with_json_everywhere(Cli::command());
    let cli = crate::outcome::with_read_backs_said(cli);
    crate::args::with_the_tables_said(cli)
}

/// Parse the command line, or print the refusal and exit. A 26 spelling
/// is answered with its one sentence and nothing else. A mistaken
/// `smix fill` (a forgotten `--text`) made clap print the text it took
/// for a stray argument — a password, on 2026-11-02. For `fill` every
/// value but the selector and the device's own flags is masked first.
pub(crate) fn parse_or_exit() -> Cli {
    use crate::outcome::unparsed;
    // only whether a variable is set and non-empty is read, so bytes that are not UTF-8 still count as set
    let env = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
    let typed: Vec<String> = std::env::args().collect();
    let argv = match selector_flags::rewrite(typed.clone()) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("error: {why}");
            unparsed::refused(&typed, &why);
            std::process::exit(2);
        }
    };
    if crate::outcome::version::asked_as_an_object(&argv) {
        crate::outcome::version::print();
        std::process::exit(0);
    }
    let parsed = command_line()
        .try_get_matches_from(&argv)
        .and_then(|mut matches| {
            crate::outcome::adopt(&matches);
            let run_env_port = runner_port_from_env(&matches, &["run"]);
            let runner_env_port = runner_port_from_env(&matches, &["runner", "cycle"])
                || runner_port_from_env(&matches, &["runner", "down"])
                || runner_port_from_env(&matches, &["runner", "supervise"]);
            let capsule_env_port = runner_port_from_env(&matches, &["capsule", "down"]);
            let mut cli = Cli::from_arg_matches_mut(&mut matches)?;
            // Clap validates both forms. Only a command-line port outranks the environment.
            if run_env_port && let Cmd::Run(args) = &mut cli.cmd {
                args.runner_port = None;
            }
            if let Cmd::Runner {
                action:
                    RunnerAction::Cycle {
                        runner_port_from_env,
                        ..
                    }
                    | RunnerAction::Down {
                        runner_port_from_env,
                        ..
                    }
                    | RunnerAction::Supervise {
                        runner_port_from_env,
                        ..
                    },
            } = &mut cli.cmd
            {
                *runner_port_from_env = runner_env_port;
            }
            if let Cmd::Capsule {
                action:
                    crate::args::CapsuleAction::Down {
                        runner_port_from_env,
                        ..
                    },
            } = &mut cli.cmd
            {
                *runner_port_from_env = capsule_env_port;
            }
            Ok(cli)
        });
    let old_spelling = match &parsed {
        Ok(cli) => {
            legacy::refusal(&argv, &env, None).or_else(|| legacy::read_another_way(&cli.cmd))
        }
        Err(e) if e.use_stderr() => legacy::refusal(&argv, &env, Some(e)),
        Err(_) => None,
    };
    if let Some(sentence) = old_spelling {
        eprintln!("{sentence}");
        unparsed::refused(&argv, sentence);
        std::process::exit(2);
    }
    match parsed {
        Ok(c) => c,
        Err(e) if e.use_stderr() && argv.get(1).map(String::as_str) == Some("fill") => {
            let said = e.render().to_string();
            let masked = mask_fill_values(&said, &argv[2..]);
            eprint!("{masked}");
            unparsed::refused(&argv, &masked);
            std::process::exit(e.exit_code());
        }
        Err(e) => {
            // help and the version are answers, not refusals
            if e.use_stderr() {
                unparsed::refused(&argv, &e.render().to_string());
            }
            e.exit()
        }
    }
}

/// Whether the `--runner-port` of the command at `path` was read from
/// `SMIX_RUNNER_PORT` instead of typed.
fn runner_port_from_env(matches: &clap::ArgMatches, path: &[&str]) -> bool {
    let mut at = matches;
    for name in path {
        match at.subcommand_matches(name) {
            Some(sub) => at = sub,
            None => return false,
        }
    }
    at.value_source("runner_port") == Some(ValueSource::EnvVariable)
}

/// `said` with every value of the `fill` arguments masked except the
/// selector (the first value) and the values of [`SAFE_VALUES`].
pub(crate) fn mask_fill_values(said: &str, args: &[String]) -> String {
    let mut out = said.to_string();
    let mut selector_seen = false;
    let mut after_safe_flag = false;
    for a in args {
        if a.starts_with('-') {
            let name = a.split('=').next().unwrap_or(a);
            if let Some((flag, value)) = a.split_once('=')
                && !SAFE_VALUES.contains(&flag)
                && !value.is_empty()
            {
                out = out.replace(value, smix_error::MASK);
            }
            after_safe_flag = SAFE_VALUES.contains(&name) && !a.contains('=');
            continue;
        }
        if after_safe_flag {
            after_safe_flag = false;
            continue;
        }
        if !selector_seen {
            selector_seen = true;
            continue;
        }
        out = out.replace(a.as_str(), smix_error::MASK);
    }
    out
}

/// What to type: `--text` as given, or the value of the environment
/// variable `--text-env` names, which keeps it off the command line and
/// out of shell history.
pub(crate) fn text_to_type(text: Option<String>, env: Option<String>) -> Result<String, String> {
    match (text, env) {
        (Some(t), None) => Ok(t),
        (None, Some(name)) => environment_text("--text-env", name),
        (Some(_), Some(_)) => Err("give --text or --text-env, not both".into()),
        (None, None) => Err("give --text, or --text-env naming the variable that holds it".into()),
    }
}

pub(crate) fn environment_text(flag: &str, name: String) -> Result<String, String> {
    std::env::var(&name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{flag} {name}: the environment variable is not set (or is empty)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_stray_value_is_masked_and_the_selector_and_device_are_not() {
        let said = "error: unexpected argument 'hunter2' found (device emulator-6554, id:pw)";
        let a = args(&["id:pw", "hunter2", "--device", "emulator-6554"]);
        assert_eq!(
            mask_fill_values(said, &a),
            "error: unexpected argument '***' found (device emulator-6554, id:pw)"
        );
        let a = args(&["id:pw", "--text=hunter2", "--bogus"]);
        assert!(!mask_fill_values("x hunter2 y", &a).contains("hunter2"));
    }

    #[test]
    fn the_text_comes_from_the_flag_or_the_named_variable() {
        assert_eq!(text_to_type(Some("a".into()), None).as_deref(), Ok("a"));
        let e = text_to_type(None, Some("SMIX_TEST_UNSET_77Q".into())).unwrap_err();
        assert!(e.contains("SMIX_TEST_UNSET_77Q"), "{e}");
        assert!(text_to_type(None, None).is_err());
    }
}
