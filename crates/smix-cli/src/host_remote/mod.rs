//! `--host <runner>`: the command runs on another machine, over ssh.
//!
//! The devices are where the simulators run, and those are not always the
//! machine an agent types on. The command line is sent as typed, with each
//! local file it reads sent ahead into a staging directory there and each
//! file it writes brought back to the path it was given; scope checks and
//! the device ledger are that machine's, and a runner with `bench-lock`
//! runs the command under `bench-lock heavy`.

use std::process::ExitCode;

use crate::host_files;
use crate::outcome::failure::say;
use smix_error::Cause;

/// Exit code for a transport failure, as ssh itself uses it.
mod after;
mod version;
use after::{bring_back, cleanup_note};

const SSH_FAILED: u8 = 255;

/// Set when this command was stopped by a signal and stopped the one over
/// there: ssh then exits as if it had failed, and it did not.
static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
mod compose;
mod files;
mod relay;
mod ssh;
use files::{Staged, rewrite, stage, stage_id};
use relay::relay;
use ssh::{parent_of, rsync, ssh};

/// Run `cmd`, typed as `argv`, on `host`.
pub(crate) fn run(host: &str, cli: &crate::Cli, argv: &[String]) -> ExitCode {
    let cmd = &cli.cmd;
    // read before anything is staged over there
    let command = crate::outcome::running().expect("--host is read off a parsed command line");
    if let Some(why) = host_files::refused(cmd) {
        say(Cause::Flow, &format!("error: --host: {why}"));
        return ExitCode::from(2);
    }
    let given = match with_the_metro_log_of_here(cmd, argv) {
        Ok(given) => given,
        Err(why) => {
            say(Cause::Flow, &format!("error: --host: {why}"));
            return ExitCode::from(2);
        }
    };
    let argv = given.as_slice();
    // a value of these never stands in the line ssh is given: they go on
    // its standard input, ahead of the caller's own
    let sent = match crate::values_ahead::Sent::of(forwarded_env(argv)) {
        Ok(sent) => sent,
        Err(why) => {
            say(Cause::Flow, &format!("error: --host: {why}"));
            return ExitCode::from(2);
        }
    };
    let base = format!(".cache/smix-host/{}", stage_id());
    let staged = match stage(&host_files::of(cmd), &base) {
        Ok(s) => s,
        Err(why) => {
            say(Cause::Flow, &format!("error: --host: {why}"));
            return ExitCode::from(2);
        }
    };
    let code = send_and_run(host, cli, (command, argv), &base, (&staged, &sent));
    bring_back(host, &staged);
    let rm = ssh(host).arg(format!("rm -rf \"$HOME/{base}\"")).status();
    if let Some(note) = cleanup_note(host, &base, rm) {
        eprintln!("{note}");
    }
    code
}

/// `argv` of a run with what this project's `.smix/config.yaml` says of the
/// Metro log: the file itself stays here.
fn with_the_metro_log_of_here(cmd: &crate::Cmd, argv: &[String]) -> Result<Vec<String>, String> {
    let crate::Cmd::Run(run) = cmd else {
        return Ok(argv.to_vec());
    };
    if run.check {
        return Ok(argv.to_vec());
    }
    let metro = crate::metro_config::MetroLog::resolve(
        run.metro_log_url.clone(),
        run.metro_log_allow.clone(),
    )?;
    if let Some(why) = crate::log_sources::not_a_pipe_for_another_machine(&metro) {
        return Err(why);
    }
    let mut metro = metro;
    if run.metro_log_url.is_some() {
        metro.url = None;
    }
    if !run.metro_log_allow.is_empty() {
        metro.allowlist.clear();
    }
    // right behind the verb: a `--` further on ends the flags
    let mut after_value = false;
    let verb = argv.iter().position(|a| {
        let is_value = std::mem::replace(&mut after_value, a == "--host" || a == "--owner");
        !is_value && a == "run"
    });
    let at = verb.expect("a parsed run has its verb on the line") + 1;
    Ok([&argv[..at], &metro.flags(), &argv[at..]].concat())
}

fn send_and_run(
    host: &str,
    cli: &crate::Cli,
    (command, argv): (&str, &[String]),
    base: &str,
    (staged, sent): (&[Staged], &crate::values_ahead::Sent),
) -> ExitCode {
    let mut dirs: Vec<String> = staged
        .iter()
        .map(|s| parent_of(&s.remote).to_owned())
        .collect();
    dirs.dedup();
    if !dirs.is_empty() {
        let mkdir = format!(
            "mkdir -p {}",
            dirs.iter()
                .map(|d| format!("\"$HOME/{d}\""))
                .collect::<Vec<_>>()
                .join(" ")
        );
        if !ssh(host).arg(mkdir).status().is_ok_and(|s| s.success()) {
            say(
                Cause::Host,
                &format!("error: --host: could not reach {host} over ssh to stage files"),
            );
            return ExitCode::from(SSH_FAILED);
        }
    }
    for (from, to) in staged.iter().filter_map(|s| s.send.as_ref()) {
        if let Err(why) = rsync(&from.to_string_lossy(), &format!("{host}:{to}")) {
            say(
                Cause::Host,
                &format!("error: --host: sending {} to {host}: {why}", from.display()),
            );
            return ExitCode::from(SSH_FAILED);
        }
    }
    let args = rewrite(argv, staged);
    let key = compose::Caller::key_here();
    let script = compose::for_line(cli, command, (args, key), sent, base);
    match relay(host, ssh(host).arg(script), staged, sent.bytes()) {
        Ok(relay::Relayed {
            unwritable: Some(gone),
            ..
        }) => {
            gone.say();
            ExitCode::from(1)
        }
        Ok(relayed) if STOPPED.load(std::sync::atomic::Ordering::SeqCst) => {
            relayed.release();
            eprintln!("smix: stopped; the command on {host} was stopped too");
            ExitCode::from(143)
        }
        Ok(relayed) => ended(host, &relayed),
        Err(e) => {
            say(
                Cause::Host,
                &format!("error: --host: could not start ssh: {e}"),
            );
            ExitCode::from(SSH_FAILED)
        }
    }
}

/// The exit of a command whose ssh ended by itself. ssh's own 255 and a
/// signal that stopped ssh are the connection's, not the command's: what
/// the command printed may be cut off, so it goes to stderr and stdout
/// carries the failure.
fn ended(host: &str, relayed: &relay::Relayed) -> ExitCode {
    use std::os::unix::process::ExitStatusExt;
    let status = relayed.status;
    let why = match (status.code(), status.signal()) {
        (Some(255), _) => format!("error: --host: ssh to {host} failed"),
        (Some(c), _) => {
            relayed.release();
            return ExitCode::from(u8::try_from(c).unwrap_or(1));
        }
        (None, Some(signal)) => {
            format!("error: --host: ssh to {host} was stopped by signal {signal}")
        }
        (None, None) => format!("error: --host: ssh to {host} ended without an exit code"),
    };
    relayed.keep_on_stderr();
    say(Cause::Host, &why);
    match status.code() {
        Some(_) => ExitCode::from(SSH_FAILED),
        None => ExitCode::from(1),
    }
}

/// `line` with each staged path, as the other machine names it (under its
/// home, or from it), replaced by the path given here.
pub(super) fn said_here(line: &str, swaps: &[(String, String)]) -> String {
    let mut line = line.to_owned();
    for (remote, local) in swaps {
        // the absolute spelling first: it contains the relative one
        if let Some(at) = line.find(&format!("/{remote}")) {
            let start = line[..at]
                .rfind(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .map_or(0, |i| i + 1);
            if line[start..at].starts_with('/') {
                line.replace_range(start..at + 1 + remote.len(), local);
                continue;
            }
        }
        line = line.replace(remote.as_str(), local);
    }
    line
}

/// `SMIX_*` settings that mean the same on the other machine, and each
/// variable a bare `--env KEY` names, so its value travels as the
/// variable and not on the command line. Paths of this one and
/// `SMIX_HOST` itself stay here; so does a `SMIX_*` name no shell can
/// export, which no setting has.
fn forwarded_env(args: &[String]) -> Vec<(String, std::ffi::OsString)> {
    let named = bare_env_names(args);
    let mut out: Vec<(String, std::ffi::OsString)> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v)))
        .filter(|(k, _)| keeps(k) && crate::values_ahead::is_name(k))
        .collect();
    for name in named {
        if out.iter().all(|(k, _)| *k != name)
            && let Some(v) = std::env::var_os(&name)
        {
            out.push((name, v));
        }
    }
    out
}

/// The variables a command takes a value from by name: `--env KEY` and
/// `--child-env KEY` without a value, and every `--text-env VAR` and
/// `--reads-env VAR`.
fn bare_env_names(args: &[String]) -> Vec<String> {
    const NAMING: [&str; 4] = ["--env", "--child-env", "--text-env", "--reads-env"];
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = if NAMING.contains(&a.as_str()) {
            it.next().map(String::as_str)
        } else {
            NAMING
                .iter()
                .find_map(|f| a.strip_prefix(f).and_then(|r| r.strip_prefix('=')))
        };
        if let Some(v) = v.filter(|v| !v.is_empty() && !v.contains('=')) {
            out.push(v.to_string());
        }
    }
    out
}

fn keeps(key: &str) -> bool {
    key.starts_with("SMIX_")
        && key != "SMIX_HOST"
        && !["DIR", "PATH", "JSON", "FILE", "BIN", "PROJECT", "WORKSPACE"]
            .iter()
            .any(|w| key.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_names_the_path_given_here_in_either_spelling() {
        let swaps = [(
            ".cache/smix-host/1/0/shot.png".to_owned(),
            "out/shot.png".to_owned(),
        )];
        assert_eq!(
            said_here("wrote .cache/smix-host/1/0/shot.png", &swaps),
            "wrote out/shot.png"
        );
        assert_eq!(
            said_here(
                "wrote \"/Users/x/.cache/smix-host/1/0/shot.png\" (12 KB)",
                &swaps
            ),
            "wrote \"out/shot.png\" (12 KB)"
        );
        assert_eq!(
            said_here("nothing staged here", &swaps),
            "nothing staged here"
        );
    }

    #[test]
    fn only_settings_that_mean_the_same_there_go() {
        assert!(keeps("SMIX_LEASE_HOLDER"));
        assert!(keeps("SMIX_OWNER"));
        assert!(keeps("SMIX_TIMING"));
        assert!(!keeps("SMIX_HOST"));
        let args = [
            "run",
            "--env",
            "QA_PASSWORD",
            "--env",
            "A=1",
            "--env=QA_EMAIL",
            "f.yaml",
        ]
        .map(String::from);
        assert_eq!(bare_env_names(&args), ["QA_PASSWORD", "QA_EMAIL"]);
        let fill = ["fill", "--text-env", "QA_PASSWORD", "--id", "pw"].map(String::from);
        assert_eq!(bare_env_names(&fill), ["QA_PASSWORD"]);
        let fill = ["fill", "--text-env=QA_PASSWORD"].map(String::from);
        assert_eq!(bare_env_names(&fill), ["QA_PASSWORD"]);
        let fill = ["fill", "--text-env", "QA_NAME", "--reads-env", "QA_READS"].map(String::from);
        assert_eq!(bare_env_names(&fill), ["QA_NAME", "QA_READS"]);
        assert!(!keeps("SMIX_MACHINE_DIR"));
        assert!(!keeps("SMIX_SIMS_JSON"));
        assert!(!keeps("SMIX_WORKSPACE"));
        assert!(!keeps("HOME"));
    }
}
