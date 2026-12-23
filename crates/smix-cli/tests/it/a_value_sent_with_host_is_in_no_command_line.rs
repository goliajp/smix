//! `--host` and `run --nodes` send the values of the variables a command
//! reads by name (`--text-env`, `--reads-env`, `--child-env NAME`,
//! `--env NAME`, every `SMIX_*`) on ssh's standard input, ahead of the
//! caller's own input. The line ssh is given, which every process on both
//! machines can read while the command runs, holds their names only.
//!
//! The `ssh` here is a stand-in that writes down the arguments it was given
//! and runs the line in a real shell, each of sh, bash, zsh and dash, with
//! its standard input and none of this machine's variables but `HOME` and
//! `PATH`, so a value the command over there has is one that was sent; `bench-lock` is a stand-in too, which writes down its
//! own arguments and runs the command. Every check that a value is in no
//! argument list stands beside one that the command over there got it.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::executable;
use super::xcrun_stand_in::{first_on, host_path};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Made-up values with every kind of byte a shell or a line could change.
const VALUES: [(&str, &str); 6] = [
    ("QA_TEXT", "line one\nline two\n"),
    ("QA_READS", "it's \"quoted\" \\ back"),
    ("QA_CHILD", "  blanks either side  "),
    ("SMIX_R64_PROBE", "日本語 ü $HOME `id` $(id)"),
    ("QA_EMPTY", ""),
    ("QA_DOLLAR", "$1 %s %d \\101"),
];

/// The shells sshd may start the line with that this machine has.
fn shells() -> Vec<PathBuf> {
    let path = host_path();
    let found: Vec<PathBuf> = ["sh", "bash", "zsh", "dash"]
        .iter()
        .filter_map(|s| first_on(&path, s))
        .collect();
    // a shell this machine lacks is not proved here; which ones must be
    // here is said, so a missing one is a failure and not a skip
    let must: &[&str] = if cfg!(target_os = "macos") {
        &["sh", "bash", "zsh", "dash"]
    } else {
        &["sh", "bash", "dash"]
    };
    for name in must {
        assert!(
            found.iter().any(|p| p.ends_with(name)),
            "{name} is not on this machine's PATH"
        );
    }
    found
}

/// A directory with the stand-ins, and where they write down what they saw.
struct Far {
    dir: tempfile::TempDir,
}

impl Far {
    fn new(shell: &Path) -> Self {
        let far = Self {
            dir: tempfile::tempdir().expect("a temp dir is available in tests"),
        };
        for d in ["bin", "calls", "home", "seen"] {
            std::fs::create_dir_all(far.at(d)).expect("the temp dir is writable");
        }
        executable(
            &far.at("bin/ssh"),
            &format!(
                "#!/bin/sh\n\
                 d='{calls}'; n=$(ls \"$d\" | wc -l | tr -d ' ')\n\
                 for a in \"$@\"; do printf '%s\\0' \"$a\"; done > \"$d/ssh-$n\"\n\
                 line=$(printf '%s' \"$4\" | sed 's#/usr/local/bin/bench-lock#{lock}#g')\n\
                 there() {{ env -i \"HOME=$HOME\" \"PATH=$PATH\" {shell} \"$@\"; }}\n\
                 if [ -n \"$STAND_IN_CUT\" ]; then head -c \"$STAND_IN_CUT\" | there -c \"$line\"; exit $?; fi\n\
                 there -c \"$line\"\n",
                calls = far.at("calls").display(),
                lock = far.at("bin/bench-lock").display(),
                shell = shell.display(),
            ),
        );
        // a stand-in that says it is there: `[ -x ]` is asked of its path
        executable(
            &far.at("bin/bench-lock"),
            &format!(
                "#!/bin/sh\n\
                 for a in \"$@\"; do printf '%s\\0' \"$a\"; done > '{calls}/bench-lock'\n\
                 shift 5\n\
                 exec \"$@\"\n",
                calls = far.at("calls").display(),
            ),
        );
        let names: Vec<&str> = VALUES.iter().map(|(k, _)| *k).collect();
        executable(
            &far.at("bin/far-smix"),
            &format!(
                "#!/bin/sh\n\
                 case \"$1\" in --version) echo 'smix 0.0.0'; exit 0;; esac\n\
                 s='{seen}'\n\
                 for a in \"$@\"; do printf '%s\\0' \"$a\"; done > \"$s/argv\"\n\
                 for k in {names}; do printenv \"$k\" > \"$s/env-$k\" || echo unset > \"$s/unset-$k\"; done\n\
                 [ -e \"$s/no-read\" ] && exit 0\n\
                 cat > \"$s/stdin\"\n",
                seen = far.at("seen").display(),
                names = names.join(" "),
            ),
        );
        far
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// `smix --host far-host` with `line`, every value set by its name.
    fn smix(&self, tag: &str, line: &[&str]) -> (Command, super::scratch::Scratch) {
        let m = machine(&format!("host-values-{tag}"));
        let mut c = smix(&m, &[&["--host", "far-host"][..], line].concat());
        c.env(
            "PATH",
            format!("{}:{}", self.at("bin").display(), host_path()),
        )
        .env("HOME", self.at("home"))
        .env("SMIX_HOST_SMIX", self.at("bin/far-smix"))
        .env_remove("BENCH_LOCK_KEY");
        for (k, v) in VALUES {
            c.env(k, v);
        }
        (c, m)
    }

    /// Every argument list the stand-ins were given.
    fn argvs(&self) -> Vec<(String, Vec<Vec<u8>>)> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(self.at("calls")).expect("the calls directory") {
            let entry = entry.expect("an entry");
            let bytes = std::fs::read(entry.path()).expect("a call written down");
            let args = bytes
                .split(|b| *b == 0)
                .filter(|a| !a.is_empty())
                .map(<[u8]>::to_vec)
                .collect();
            out.push((entry.file_name().to_string_lossy().into_owned(), args));
        }
        out
    }

    fn seen(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.at("seen").join(name)).ok()
    }
}

/// The names [`FILL`] sends, with `SMIX_R64_PROBE`, and those [`LAUNCH`] sends.
const FILL_SENDS: [&str; 3] = ["QA_TEXT", "QA_READS", "SMIX_R64_PROBE"];
const LAUNCH_SENDS: [&str; 4] = ["QA_CHILD", "QA_EMPTY", "QA_DOLLAR", "SMIX_R64_PROBE"];

const LAUNCH: [&str; 11] = [
    "sim",
    "launch",
    "--app",
    "com.example.app",
    "--device",
    "far-device",
    "--child-env",
    "QA_CHILD",
    "--child-env",
    "QA_EMPTY",
    "--child-env=QA_DOLLAR",
];

const FILL: [&str; 9] = [
    "fill",
    "id:pw",
    "--text-env",
    "QA_TEXT",
    "--reads-env",
    "QA_READS",
    "--device",
    "far-device",
    "--json",
];

/// No value of [`VALUES`] (but the empty one) is in any argument list, the
/// command's own over there included, and the main ssh call names the
/// variables `sends` once.
fn in_no_argument_list(far: &Far, tag: &str, sends: &[&str]) {
    let mut argvs = far.argvs();
    let there = far.seen("argv").expect("the command over there ran");
    argvs.push((
        "the command over there".into(),
        there.split(|b| *b == 0).map(<[u8]>::to_vec).collect(),
    ));
    let ssh_calls = argvs.iter().filter(|(n, _)| n.starts_with("ssh-")).count();
    assert!(
        ssh_calls >= 2,
        "{tag}: the stand-in ssh was not called: {argvs:?}"
    );
    let lock = argvs.iter().filter(|(n, _)| n == "bench-lock").count();
    assert_eq!(lock, 1, "{tag}: the command did not run under the lock");
    let mut named = 0;
    for (call, args) in &argvs {
        for arg in args {
            for (k, v) in VALUES.iter().filter(|(_, v)| !v.is_empty()) {
                assert!(
                    !contains(arg, v.as_bytes()),
                    "{tag}: the value of {k} is in an argument of {call}: {}",
                    String::from_utf8_lossy(arg)
                );
            }
            if sends
                .iter()
                .all(|k| contains(arg, format!("export {k}=").as_bytes()))
            {
                named += 1;
            }
        }
    }
    assert_eq!(
        named, 1,
        "{tag}: the line given to ssh names the variables once"
    );
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The command over there got each value `sends` names as it is here, and
/// none of the others: it has no variable of this machine's but those sent.
fn every_value_arrived(far: &Far, tag: &str, sends: &[&str]) {
    let mut arrived = 0;
    for (k, _) in VALUES.iter().filter(|(k, _)| !sends.contains(k)) {
        assert_eq!(
            far.seen(&format!("unset-{k}")).as_deref(),
            Some(&b"unset\n"[..]),
            "{tag}: {k} was not sent and is set there"
        );
    }
    for (k, v) in VALUES.iter().filter(|(k, _)| sends.contains(k)) {
        assert_eq!(
            far.seen(&format!("unset-{k}")),
            None,
            "{tag}: {k} was not set there"
        );
        let got = far.seen(&format!("env-{k}")).unwrap_or_default();
        assert_eq!(
            String::from_utf8_lossy(&got),
            format!("{v}\n"),
            "{tag}: {k} arrived changed"
        );
        arrived += 1;
    }
    assert_eq!(arrived, sends.len());
}

fn finished_within(mut child: std::process::Child, limit: Duration, tag: &str) -> Output {
    let start = Instant::now();
    while child.try_wait().expect("smix can be waited for").is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            panic!("{tag}: smix was still running after {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().expect("smix ended")
}

#[test]
fn values_go_ahead_of_binary_input_in_every_shell() {
    let input: Vec<u8> = (0..300_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
    let shells = shells();
    let mut runs = 0;
    for shell in &shells {
        for (line, sends) in [
            (&FILL[..], &FILL_SENDS[..]),
            (&LAUNCH[..], &LAUNCH_SENDS[..]),
        ] {
            let tag = format!("{} {}", shell.display(), line[0]);
            let far = Far::new(shell);
            let (mut c, _m) = far.smix("binary", line);
            let mut child = c
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("smix starts");
            child
                .stdin
                .take()
                .expect("a pipe")
                .write_all(&input)
                .expect("smix takes its input");
            let out = finished_within(child, Duration::from_secs(60), &tag);
            assert_eq!(out.status.code(), Some(0), "{tag}: {}", text(&out));
            every_value_arrived(&far, &tag, sends);
            assert!(
                far.seen("stdin") == Some(input.clone()),
                "{tag}: the input over there is not the input given here"
            );
            in_no_argument_list(&far, &tag, sends);
            runs += 1;
        }
    }
    assert_eq!(runs, shells.len() * 2);
}

#[test]
fn an_empty_or_closed_input_reaches_the_command_empty() {
    for tag in ["empty", "ended", "no-descriptor"] {
        let far = Far::new(Path::new("/bin/sh"));
        let (mut c, _m) = far.smix(tag, &FILL);
        match tag {
            "empty" => c.stdin(Stdio::null()),
            "ended" => c.stdin(Stdio::piped()),
            _ => {
                // SAFETY: close(2) only, between fork and exec
                unsafe {
                    std::os::unix::process::CommandExt::pre_exec(&mut c, || {
                        libc::close(0);
                        Ok(())
                    })
                }
            }
        };
        let mut child = c
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("smix starts");
        drop(child.stdin.take());
        let out = finished_within(child, Duration::from_secs(60), tag);
        assert_eq!(out.status.code(), Some(0), "{tag}: {}", text(&out));
        every_value_arrived(&far, tag, &FILL_SENDS);
        assert_eq!(far.seen("stdin"), Some(Vec::new()), "{tag}");
        in_no_argument_list(&far, tag, &FILL_SENDS);
    }
}

#[test]
fn an_input_that_stays_open_does_not_hold_smix_once_the_command_ended() {
    let far = Far::new(Path::new("/bin/sh"));
    std::fs::write(far.at("seen/no-read"), "").expect("the temp dir is writable");
    let (mut c, _m) = far.smix("open", &FILL);
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("smix starts");
    // held open, and never written to, until smix has ended
    let open = child.stdin.take();
    let out = finished_within(child, Duration::from_secs(60), "open");
    drop(open);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    every_value_arrived(&far, "open", &FILL_SENDS);
    assert_eq!(far.seen("stdin"), None, "the command read no input");
    in_no_argument_list(&far, "open", &FILL_SENDS);
}

#[test]
fn input_from_a_terminal_reaches_the_command() {
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty fills two descriptors this test owns from here on
    let opened = unsafe {
        libc::openpty(
            &raw mut master,
            &raw mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(opened, 0, "a pseudo-terminal is available in tests");
    // SAFETY: both were just opened and are owned by nothing else
    let (master, slave) = unsafe {
        use std::os::fd::FromRawFd;
        (
            std::fs::File::from_raw_fd(master),
            std::os::fd::OwnedFd::from_raw_fd(slave),
        )
    };
    let far = Far::new(Path::new("/bin/sh"));
    let (mut c, _m) = far.smix("terminal", &FILL);
    let child = c
        .stdin(Stdio::from(slave))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("smix starts");
    let mut keys = &master;
    // a line, then the end of input as a terminal says it
    keys.write_all(b"typed at a terminal\n\x04")
        .expect("the terminal takes keys");
    let out = finished_within(child, Duration::from_secs(60), "terminal");
    drop(master);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    every_value_arrived(&far, "terminal", &FILL_SENDS);
    assert_eq!(
        far.seen("stdin")
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        Some("typed at a terminal\n".to_owned())
    );
    in_no_argument_list(&far, "terminal", &FILL_SENDS);
}

#[test]
fn values_cut_short_run_nothing_and_say_so() {
    let far = Far::new(Path::new("/bin/sh"));
    let (mut c, _m) = far.smix("cut", &FILL);
    let out = c
        .env("STAND_IN_CUT", "30")
        .stdin(Stdio::null())
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(255), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(
            "--host: the values sent ahead of standard input did not arrive whole; \
             the command was not run"
        ),
        "{}",
        text(&out)
    );
    assert_eq!(far.seen("argv"), None, "the command ran over there");
    // the stand-in did run the line: it read the first value whole
    assert!(
        far.argvs().iter().any(|(n, _)| n.starts_with("ssh-")),
        "the stand-in ssh was not called"
    );
}

#[test]
fn a_name_no_shell_can_set_is_refused_before_ssh() {
    let far = Far::new(Path::new("/bin/sh"));
    let (mut c, _m) = far.smix(
        "bad-name",
        &[
            "fill",
            "id:pw",
            "--text-env",
            "qa-text",
            "--device",
            "far-device",
        ],
    );
    let out = c.env("qa-text", "v").output().expect("smix runs");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("`qa-text` cannot be set on the other machine"),
        "{}",
        text(&out)
    );
    assert!(far.argvs().is_empty(), "ssh was called");
}

#[test]
fn run_nodes_sends_a_value_read_by_name_on_ssh_s_input() {
    let far = Far::new(Path::new("/bin/sh"));
    let repo = far.at("repo");
    for d in ["target/release", "crates", "work"] {
        std::fs::create_dir_all(repo.join(d)).expect("the temp dir is writable");
    }
    std::fs::write(repo.join("target/.smix-fed-stamp"), "").expect("write the stamp");
    executable(
        &repo.join("target/release/smix"),
        &format!(
            "#!/bin/sh\n\
             s='{seen}'\n\
             for a in \"$@\"; do printf '%s\\0' \"$a\"; done > \"$s/argv\"\n\
             printenv QA_TEXT > \"$s/env-QA_TEXT\" || echo unset > \"$s/unset-QA_TEXT\"\n\
             for a in \"$@\"; do case \"$a\" in *.yaml) \
             printf '{{\"flow\":\"%s\",\"runOutcome\":\"passed\"}}\\n' \"$a\";; esac; done\n",
            seen = far.at("seen").display(),
        ),
    );
    let work = repo.join("work");
    std::fs::write(
        work.join("a.yaml"),
        "appId: com.example.app\n---\n- launchApp\n",
    )
    .expect("write a flow");
    std::fs::write(
        work.join("nodes.yaml"),
        format!(
            "nodes:\n  - name: near\n    host: near\n    repo: {}\n    \
             devices: [{{ device: sim-1, platform: ios }}]\n",
            repo.display()
        ),
    )
    .expect("write a roster");
    let m = machine("host-values-nodes");
    let typed = "QA_TYPED=typed-on-the-line";
    let out = smix(
        &m,
        &[
            "run",
            "a.yaml",
            "--nodes",
            "nodes.yaml",
            "--env",
            "QA_TEXT",
            "--env",
            typed,
        ],
    )
    .current_dir(&work)
    .env(
        "PATH",
        format!("{}:{}", far.at("bin").display(), host_path()),
    )
    .env("QA_TEXT", VALUES[0].1)
    .stdin(Stdio::null())
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert_eq!(
        far.seen("env-QA_TEXT")
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        Some(format!("{}\n", VALUES[0].1)),
        "the node did not get the value"
    );
    let argvs = far.argvs();
    let (mut named, mut as_typed) = (0, 0);
    for (call, args) in &argvs {
        for arg in args {
            assert!(
                !contains(arg, VALUES[0].1.as_bytes()),
                "the value is in an argument of {call}: {}",
                String::from_utf8_lossy(arg)
            );
            named += usize::from(
                contains(arg, b"export QA_TEXT=") && contains(arg, b"'--env' 'QA_TEXT'"),
            );
            as_typed += usize::from(contains(arg, typed.as_bytes()));
        }
    }
    assert_eq!(named, 1, "the node's line names the variable: {argvs:?}");
    // a value typed on the line is the caller's own line, passed as typed
    assert_eq!(as_typed, 1, "{argvs:?}");
}
