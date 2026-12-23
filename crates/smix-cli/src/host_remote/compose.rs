//! What `--host` runs over there for one command: whether it takes the
//! machine's lock, the key the lock files it under, and a boot's own steps.

use super::ssh::{boot_steps, keep_while_up, quote, remote_script};

/// The variable a caller names its own lock key in, as `bench-lock` reads it.
const KEY_ENV: &str = "BENCH_LOCK_KEY";

/// What the caller says of itself, for the lock's key.
pub(super) struct Caller {
    /// The key the caller already runs under; it is used as it is.
    pub(super) key: Option<String>,
    /// The project the caller works for: its owner up to the first colon.
    pub(super) project: Option<String>,
}

impl Caller {
    /// The key this process was started under, if its caller named one.
    pub(super) fn key_here() -> Option<String> {
        std::env::var_os(KEY_ENV).map(|k| k.to_string_lossy().into_owned())
    }

    /// The caller whose environment has `key` under [`KEY_ENV`] and whose
    /// owner is `owner`; a key set and empty names nothing. An owner names
    /// its project before its first colon (`shop:q477acc` works for
    /// `shop`); what follows changes from run to run and stays out of
    /// the key. A first part that is empty, or not a word the lock's key
    /// is made of, names no project.
    fn said(key: Option<String>, owner: Option<&str>) -> Self {
        let project = owner
            .and_then(|o| o.split(':').next())
            .filter(|p| {
                !p.is_empty()
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            })
            .map(str::to_owned);
        Self {
            key: key.filter(|k| !k.is_empty()),
            project,
        }
    }

    /// The key for one kind of step: the same for every run of it, so the
    /// lock's scheduler can learn how long such a step takes.
    fn key(&self, step: &str) -> String {
        match &self.key {
            Some(key) => key.clone(),
            None => format!("smix:{}:{step}", self.project.as_deref().unwrap_or("-")),
        }
    }

    /// The key the declaration kept for a booted device is filed under:
    /// never the key of the step that booted it, which takes seconds while
    /// the declaration stays for as long as the device is up.
    fn keeper_key(&self, step: &str) -> String {
        format!("{}-keeper", self.key(step))
    }
}

/// The shell line for the command line `cli` was parsed from, for a
/// caller running under `key`.
pub(super) fn for_line(
    cli: &crate::Cli,
    command: &str,
    (args, key): (Vec<String>, Option<String>),
    sent: &crate::values_ahead::Sent,
    base: &str,
) -> String {
    script(
        &cli.cmd,
        command,
        args,
        sent,
        base,
        &Caller::said(key, cli.owner.as_deref()),
    )
}

/// The shell line for `cmd`, parsed from `args` and named `command` (`sim
/// boot`) by the command line's own parser.
fn script(
    cmd: &crate::Cmd,
    command: &str,
    args: Vec<String>,
    sent: &crate::values_ahead::Sent,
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
        sent,
        (&caller.key(&step), &until),
        &prelude,
        drives,
        boot.map(|(device, wait_ms)| {
            keep_while_up(device, wait_ms.div_ceil(1000), &caller.keeper_key(&step))
        })
        .as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::FromArgMatches;

    /// The script for a command line typed here, as `--host` composes it.
    fn composed(line: &[&str], caller: &Caller) -> String {
        let argv: Vec<String> = line.iter().map(|a| (*a).to_owned()).collect();
        let mut matches = crate::args::parsed::matches(&argv)
            .unwrap_or_else(|e| panic!("{line:?} does not parse: {e}"));
        let command = crate::outcome::command_path(&matches).0;
        let cli = crate::Cli::from_arg_matches_mut(&mut matches).expect("a parsed line");
        script(
            &cli.cmd,
            &command,
            super::super::rewrite(&argv, &[]),
            &crate::values_ahead::Sent::default(),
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

    fn caller(key: Option<&str>, owner: Option<&str>) -> Caller {
        Caller::said(key.map(str::to_owned), owner)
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
    fn a_command_under_the_lock_names_its_project_and_its_verb() {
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
    fn without_an_owner_the_key_says_so() {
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
        let theirs = caller(Some("shop:e2e:login"), Some("qa"));
        for line in [&TAP[..], &RUN[..]] {
            let script = composed(line, &theirs);
            let locks = locks(&script);
            assert_eq!(locks.len(), 1, "{script}");
            assert!(
                locks[0].starts_with("heavy --key 'shop:e2e:login' --until "),
                "{}",
                locks[0]
            );
        }
        for line in [&BOOT[..], &UP[..]] {
            let script = composed(line, &theirs);
            let locks = locks(&script);
            assert_eq!(locks.len(), 2, "{script}");
            assert!(
                locks[0].starts_with("heavy --key 'shop:e2e:login' --until "),
                "{}",
                locks[0]
            );
            assert!(
                locks[1].starts_with(r#"hold --key '"'"'shop:e2e:login-keeper'"'"' --until "#),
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
    fn a_key_with_a_quote_in_it_is_one_word_inside_the_watch_too() {
        // the watch is itself one quoted word, so its key is quoted twice
        let odd = caller(Some("it's"), None);
        let script = composed(&BOOT, &odd);
        let locks = locks(&script);
        assert_eq!(locks.len(), 2, "{script}");
        assert!(
            locks[0].starts_with(r#"heavy --key 'it'"'"'s' --until "#),
            "{}",
            locks[0]
        );
        // unquoting the outer word once leaves `--key 'it'"'"'s-keeper'`
        let outer = locks[1].replace(r#"'"'"'"#, "'");
        assert!(
            outer.starts_with(r#"hold --key 'it'"'"'s-keeper' --until "#),
            "{outer}"
        );
    }

    #[test]
    fn the_owner_typed_on_the_line_is_the_one_in_the_key() {
        let key_of = |line: &[&str]| -> String {
            let argv: Vec<String> = line.iter().map(|a| (*a).to_owned()).collect();
            let mut matches = crate::args::parsed::matches(&argv)
                .unwrap_or_else(|e| panic!("{line:?} does not parse: {e}"));
            let command = crate::outcome::command_path(&matches).0;
            let cli = crate::Cli::from_arg_matches_mut(&mut matches).expect("a parsed line");
            let args = super::super::rewrite(&argv, &[]);
            let script = for_line(
                &cli,
                &command,
                (args, None),
                &crate::values_ahead::Sent::default(),
                ".cache/smix-host/1",
            );
            let locks = locks(&script);
            assert_eq!(locks.len(), 1, "{script}");
            locks[0].split(' ').nth(2).expect("a key").to_owned()
        };
        let tap = ["text:Sign in", "--device", "qa-iphone", "--host", "mini2"];
        let line = |owner: &[&'static str]| -> Vec<&'static str> {
            [&["smix"][..], owner, &["tap"][..], &tap[..]].concat()
        };
        // the flag, which wins over an owner this test's environment may carry
        assert_eq!(
            key_of(&line(&["--owner", "shop:q477acc"])),
            "'smix:shop:tap'"
        );
        assert_eq!(key_of(&line(&["--owner=shop:q477acc"])), "'smix:shop:tap'");
        assert_eq!(key_of(&line(&["--owner", "qa"])), "'smix:qa:tap'");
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
        let set = Caller::said(Some("shop:e2e:login".to_owned()), None);
        assert_eq!(set.key("tap"), "shop:e2e:login");
        assert_eq!(set.keeper_key("sim-boot"), "shop:e2e:login-keeper");
        assert_eq!(
            Caller::said(Some(String::new()), None).key("tap"),
            "smix:-:tap"
        );
        assert_eq!(Caller::said(None, None).key("tap"), "smix:-:tap");
        assert_eq!(
            Caller::said(Some(String::new()), Some("qa")).key("tap"),
            "smix:qa:tap"
        );
    }

    #[test]
    fn the_project_is_the_owner_up_to_its_first_colon() {
        let key = |owner: Option<&str>| Caller::said(None, owner).key("tap");
        // what follows the colon names one agent or one run
        assert_eq!(key(Some("shop:q477acc")), "smix:shop:tap");
        assert_eq!(key(Some("shop:e2e:login")), "smix:shop:tap");
        assert_eq!(key(Some("shop")), "smix:shop:tap");
        assert_eq!(key(Some("smix:results-r12")), "smix:smix:tap");
        assert_eq!(key(Some("my-app_2.x:1")), "smix:my-app_2.x:tap");
        for none in [None, Some(""), Some(":q477acc"), Some("two words:1")] {
            assert_eq!(key(none), "smix:-:tap", "{none:?}");
        }
        let agent = caller(None, Some("shop:q477acc"));
        assert_eq!(
            locks(&composed(&TAP, &agent)),
            ["heavy --key 'smix:shop:tap' --until '+10m smix tap (.cache/smix-host/1)'"]
        );
        let keys: Vec<String> = locks(&composed(&BOOT, &agent))
            .iter()
            .map(|lock| lock.split(' ').nth(2).expect("a key").to_owned())
            .collect();
        assert_eq!(
            keys,
            [
                "'smix:shop:sim-boot'",
                r#"'"'"'smix:shop:sim-boot-keeper'"'"'"#
            ]
        );
    }

    #[test]
    fn nothing_that_names_one_device_or_one_run_is_in_the_key() {
        // the device, the port, the flow file, the app and the staging
        // directory are all typed on these lines
        let agent = caller(None, Some("shop:q477acc"));
        for line in [&TAP[..], &BOOT[..], &RUN[..], &UP[..]] {
            let script = composed(line, &agent);
            let locks = locks(&script);
            assert!(matches!(locks.len(), 1 | 2), "{script}");
            for lock in locks {
                let key = lock
                    .split(' ')
                    .nth(2)
                    .expect("a key")
                    .trim_matches(|c| c == '\'' || c == '"');
                let rest = key.strip_prefix("smix:shop:").expect(key);
                assert!(
                    rest.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                    "{key}"
                );
                for typed in [
                    "00008110",
                    "qa-iphone",
                    "22187",
                    "login",
                    "example",
                    "q477acc",
                ] {
                    assert!(!key.contains(typed), "{key} carries {typed}");
                }
            }
        }
    }
}
