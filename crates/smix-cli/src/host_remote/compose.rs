//! What `--host` runs over there for one command: whether it takes the
//! machine's lock, the key the lock files it under, and a boot's own steps.

use super::ssh::{boot_steps, keep_while_up, quote, remote_script};

/// The variable a caller names its own lock key in, as `bench-lock` reads it.
const KEY_ENV: &str = "BENCH_LOCK_KEY";

/// What the caller says of itself, for the lock's key.
pub(super) struct Caller {
    /// The key the caller already runs under; it is used as it is.
    pub(super) key: Option<String>,
    /// The lease scope the caller works in.
    pub(super) scope: Option<String>,
}

impl Caller {
    pub(super) fn here() -> Self {
        Self::said(std::env::var(KEY_ENV).ok())
    }

    /// The caller whose environment has `key` under [`KEY_ENV`]; one set
    /// and empty names nothing.
    fn said(key: Option<String>) -> Self {
        Self {
            key: key.filter(|k| !k.is_empty()),
            // which scope a holder has is written on the other machine,
            // and nothing on this one names it
            scope: None,
        }
    }

    /// The key for one kind of step: the same for every run of it, so the
    /// lock's scheduler can learn how long such a step takes.
    fn key(&self, step: &str) -> String {
        match &self.key {
            Some(key) => key.clone(),
            None => format!("smix:{}:{step}", self.scope.as_deref().unwrap_or("-")),
        }
    }
}

/// The shell line for `cmd`, parsed from `args` and named `command` (`sim
/// boot`) by the command line's own parser.
pub(super) fn script(
    cmd: &crate::Cmd,
    command: &str,
    args: Vec<String>,
    env: &[(String, String)],
    base: &str,
    caller: &Caller,
) -> String {
    let boot = match cmd {
        crate::Cmd::Sim {
            action: crate::SimAction::Boot {
                device, wait_ms, ..
            },
        } => Some((device.as_str(), *wait_ms)),
        // `runner up` boots a simulator that is not running
        crate::Cmd::Runner {
            action: crate::RunnerAction::Up { device, .. },
        } => Some((device.as_str(), 0)),
        _ => None,
    };
    // a command that drives no device, or that only waits (for a scope,
    // for room to boot), holds no lock while it waits: a holder waiting
    // inside `bench-lock heavy` keeps a queued benchmark, and every job
    // behind that, waiting with it
    let drives = !matches!(
        crate::command_devices::of(cmd),
        crate::command_devices::Touches::Nothing
    );
    let (args, prelude, until) = match boot {
        Some((device, wait)) => {
            let (prelude, until) = boot_steps(device, wait);
            (crate::boot_lock::without_wait(args), prelude, until)
        }
        None => (
            args,
            String::new(),
            quote(&format!("+10m smix {command} ({base})")),
        ),
    };
    let step = command.replace(' ', "-");
    remote_script(
        &args,
        env,
        (&caller.key(&step), &until),
        &prelude,
        drives,
        boot.map(|(device, wait_ms)| {
            keep_while_up(
                device,
                wait_ms.div_ceil(1000),
                &caller.key(&format!("{step}-keeper")),
            )
        })
        .as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::{CommandFactory, FromArgMatches};

    /// The script for a command line typed here, as `--host` composes it.
    fn composed(line: &[&str], caller: &Caller) -> String {
        let argv: Vec<String> = line.iter().map(|a| (*a).to_owned()).collect();
        let mut matches = crate::outcome::with_json_everywhere(crate::Cli::command())
            .try_get_matches_from(&argv)
            .unwrap_or_else(|e| panic!("{line:?} does not parse: {e}"));
        let command = crate::outcome::command_path(&matches).0;
        let cli = crate::Cli::from_arg_matches_mut(&mut matches).expect("a parsed line");
        script(
            &cli.cmd,
            &command,
            super::super::rewrite(&argv, &[]),
            &[],
            ".cache/smix-host/1",
            caller,
        )
    }

    /// Every `bench-lock` call in `script`, from the mode up to its command.
    fn locks(script: &str) -> Vec<&str> {
        script
            .split("/usr/local/bin/bench-lock ")
            .skip(1)
            .filter(|rest| !rest.starts_with("status") && !rest.starts_with("];"))
            .map(|rest| {
                let end = ["\"$S\"", "sh -c"]
                    .iter()
                    .filter_map(|stop| rest.find(stop))
                    .min()
                    .expect("a lock is followed by its command");
                rest[..end].trim_end()
            })
            .collect()
    }

    fn caller(key: Option<&str>, scope: Option<&str>) -> Caller {
        Caller {
            key: key.map(str::to_owned),
            scope: scope.map(str::to_owned),
        }
    }

    const TAP: [&str; 7] = [
        "smix",
        "tap",
        "--device",
        "00008110-000A1C2E3F88801E",
        "text:Sign in",
        "--host",
        "mini2",
    ];
    const BOOT: [&str; 7] = [
        "smix",
        "sim",
        "boot",
        "--device",
        "qa-iphone",
        "--host",
        "mini2",
    ];
    const RUN: [&str; 7] = [
        "smix",
        "run",
        "e2e/login.yaml",
        "--runner-port",
        "22187",
        "--host",
        "mini2",
    ];
    const UP: [&str; 8] = [
        "smix",
        "runner",
        "up",
        "--device",
        "qa-iphone",
        "--app",
        "com.example.app",
        "--host=mini2",
    ];

    #[test]
    fn a_command_under_the_lock_names_its_scope_and_its_verb() {
        let qa = caller(None, Some("qa"));
        assert_eq!(
            locks(&composed(&TAP, &qa)),
            ["heavy --key 'smix:qa:tap' --until '+10m smix tap (.cache/smix-host/1)'"]
        );
        assert_eq!(
            locks(&composed(&RUN, &qa)),
            ["heavy --key 'smix:qa:run' --until '+10m smix run (.cache/smix-host/1)'"]
        );
        let boots = "--until \"smix boots qa-iphone (${u:-starting}) for \
                     ${SMIX_LEASE_HOLDER:-${SMIX_OWNER:-someone}}\"";
        // the watch is one quoted word, so a quote inside it is spelled out
        let keeps = |key: &str| format!(r#"hold --key '"'"'{key}'"'"' --until "$mark ($id)""#);
        assert_eq!(
            locks(&composed(&BOOT, &qa)),
            [
                format!("heavy --key 'smix:qa:sim-boot' {boots}"),
                keeps("smix:qa:sim-boot-keeper")
            ]
        );
        assert_eq!(
            locks(&composed(&UP, &qa)),
            [
                format!("heavy --key 'smix:qa:runner-up' {boots}"),
                keeps("smix:qa:runner-up-keeper")
            ]
        );
    }

    #[test]
    fn without_a_scope_the_key_says_so() {
        let nobody = caller(None, None);
        let keys = |line: &[&str]| -> Vec<String> {
            locks(&composed(line, &nobody))
                .iter()
                .map(|lock| lock.split(' ').nth(2).expect("a key").to_owned())
                .collect()
        };
        assert_eq!(keys(&TAP), ["'smix:-:tap'"]);
        assert_eq!(keys(&RUN), ["'smix:-:run'"]);
        assert_eq!(
            keys(&BOOT),
            ["'smix:-:sim-boot'", r#"'"'"'smix:-:sim-boot-keeper'"'"'"#]
        );
        assert_eq!(
            keys(&UP),
            ["'smix:-:runner-up'", r#"'"'"'smix:-:runner-up-keeper'"'"'"#]
        );
    }

    #[test]
    fn a_key_the_caller_runs_under_is_kept_as_it_is() {
        let theirs = caller(Some("insight:e2e:login"), Some("qa"));
        for line in [&TAP[..], &RUN[..]] {
            let script = composed(line, &theirs);
            let locks = locks(&script);
            assert_eq!(locks.len(), 1, "{script}");
            assert!(
                locks[0].starts_with("heavy --key 'insight:e2e:login' --until "),
                "{}",
                locks[0]
            );
        }
        for line in [&BOOT[..], &UP[..]] {
            let script = composed(line, &theirs);
            let locks = locks(&script);
            assert_eq!(locks.len(), 2, "{script}");
            assert!(
                locks[0].starts_with("heavy --key 'insight:e2e:login' --until "),
                "{}",
                locks[0]
            );
            assert!(
                locks[1].starts_with(r#"hold --key '"'"'insight:e2e:login'"'"' --until "#),
                "{}",
                locks[1]
            );
        }
    }

    #[test]
    fn a_key_is_one_word_over_there_whatever_is_in_it() {
        let odd = caller(Some("it's; rm -rf $HOME `x`"), None);
        assert_eq!(
            locks(&composed(&TAP, &odd)),
            [
                r#"heavy --key 'it'"'"'s; rm -rf $HOME `x`' --until '+10m smix tap (.cache/smix-host/1)'"#
            ]
        );
    }

    #[test]
    fn a_command_that_drives_no_device_still_names_its_key() {
        // the lock is taken only when the command drives a device, and the
        // line that would take it is written either way
        let script = composed(
            &["smix", "sim", "list", "--host", "mini2"],
            &caller(None, None),
        );
        assert!(script.contains("if [ 0 = 1 ] && "), "{script}");
        assert_eq!(
            locks(&script),
            ["heavy --key 'smix:-:sim-list' --until '+10m smix sim list (.cache/smix-host/1)'"]
        );
    }

    #[test]
    fn a_key_set_and_empty_names_nothing() {
        let set = Caller::said(Some("insight:e2e:login".to_owned()));
        assert_eq!(set.key("tap"), "insight:e2e:login");
        assert_eq!(Caller::said(Some(String::new())).key("tap"), "smix:-:tap");
        assert_eq!(Caller::said(None).key("tap"), "smix:-:tap");
    }
}
