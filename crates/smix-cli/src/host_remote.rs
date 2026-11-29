//! `--host <runner>`: the command runs on another machine, over ssh.
//!
//! The devices are where the simulators run, and those are not always the
//! machine an agent types on. The command line is sent as typed, with each
//! local file it reads sent ahead into a staging directory there and each
//! file it writes brought back to the path it was given; scope checks and
//! the device ledger are that machine's, and a runner with `bench-lock`
//! runs the command under `bench-lock heavy`.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::host_files::{self, File};

/// Exit code for a transport failure, as ssh itself uses it.
const SSH_FAILED: u8 = 255;

/// Set when this command was stopped by a signal and stopped the one over
/// there: ssh then exits as if it had failed, and it did not.
static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One path argument and where it is on the other machine.
struct Staged {
    local: PathBuf,
    remote: String,
    /// What to send first: (local source, remote destination), `None` for
    /// an output.
    send: Option<(PathBuf, String)>,
    output: bool,
}

/// Run `cmd`, typed as `argv`, on `host`.
pub(crate) fn run(host: &str, cmd: &crate::Cmd, argv: &[String]) -> ExitCode {
    if let Some(why) = host_files::refused(cmd) {
        eprintln!("error: --host: {why}");
        return ExitCode::from(2);
    }
    let base = format!(".cache/smix-host/{}", stage_id());
    let staged = match stage(&host_files::of(cmd), &base) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("error: --host: {why}");
            return ExitCode::from(2);
        }
    };
    let code = send_and_run(host, cmd, argv, &base, &staged);
    bring_back(host, &staged);
    let _ = ssh(host).arg(format!("rm -rf \"$HOME/{base}\"")).status();
    code
}

fn send_and_run(
    host: &str,
    cmd: &crate::Cmd,
    argv: &[String],
    base: &str,
    staged: &[Staged],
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
            eprintln!("error: --host: could not reach {host} over ssh to stage files");
            return ExitCode::from(SSH_FAILED);
        }
    }
    for (from, to) in staged.iter().filter_map(|s| s.send.as_ref()) {
        if let Err(why) = rsync(&from.to_string_lossy(), &format!("{host}:{to}")) {
            eprintln!("error: --host: sending {} to {host}: {why}", from.display());
            return ExitCode::from(SSH_FAILED);
        }
    }
    let args = rewrite(argv, staged);
    let boot = match cmd {
        crate::Cmd::Sim {
            action: crate::SimAction::Boot { device, wait, .. },
        } => Some((device.as_str(), *wait)),
        // `runner up` boots a simulator that is not running
        crate::Cmd::Runner {
            action:
                crate::RunnerAction::Up {
                    device,
                    device_flag,
                    ..
                },
        } => device
            .as_ref()
            .or(device_flag.as_ref())
            .map(|d| (d.as_str(), 0)),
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
            (
                crate::boot_lock::without_wait(args.iter().cloned()),
                prelude,
                until,
            )
        }
        None => (
            args,
            String::new(),
            quote(&format!("+10m smix {} ({base})", verb(cmd))),
        ),
    };
    let script = remote_script(
        &args,
        &forwarded_env(&args),
        &until,
        &prelude,
        drives,
        boot.map(|(device, wait)| keep_while_up(device, wait))
            .as_deref(),
    );
    match relay(host, ssh(host).arg(script), staged) {
        Ok(_) if STOPPED.load(std::sync::atomic::Ordering::SeqCst) => {
            eprintln!("smix: stopped; the command on {host} was stopped too");
            ExitCode::from(143)
        }
        Ok(s) => match s.code() {
            Some(255) => {
                eprintln!("error: --host: ssh to {host} failed");
                ExitCode::from(SSH_FAILED)
            }
            Some(c) => ExitCode::from(u8::try_from(c).unwrap_or(1)),
            None => ExitCode::from(1),
        },
        Err(e) => {
            eprintln!("error: --host: could not start ssh: {e}");
            ExitCode::from(SSH_FAILED)
        }
    }
}

/// Run `cmd`, passing its output on line by line with each staged path
/// said as the path it was given here: a caller reads `wrote shot.png`, not
/// where the file sat on the other machine.
fn relay(
    host: &str,
    cmd: &mut Command,
    staged: &[Staged],
) -> std::io::Result<std::process::ExitStatus> {
    use std::io::{BufRead, Write};
    let swaps: Vec<(String, String)> = staged
        .iter()
        .map(|s| (s.remote.clone(), s.local.display().to_string()))
        .collect();
    let mut child = cmd
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let remote_pid = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let said_pid = remote_pid.clone();
    let pass = |from: Box<dyn std::io::Read + Send>, to_err: bool, swaps: Vec<(String, String)>| {
        let said_pid = said_pid.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(from).lines().map_while(Result::ok) {
                if let Some(pid) = line
                    .strip_prefix(PID_LINE)
                    .and_then(|p| p.trim().parse().ok())
                {
                    said_pid.store(pid, std::sync::atomic::Ordering::SeqCst);
                    continue;
                }
                let line = said_here(&line, &swaps);
                if to_err {
                    let _ = writeln!(std::io::stderr(), "{line}");
                } else {
                    let _ = writeln!(std::io::stdout(), "{line}");
                }
            }
        })
    };
    let out = child
        .stdout
        .take()
        .map(|o| pass(Box::new(o), false, swaps.clone()));
    let err = child.stderr.take().map(|e| pass(Box::new(e), true, swaps));
    let watch = tokio::runtime::Handle::try_current()
        .ok()
        .map(|rt| rt.spawn(end_on_signal(host.to_owned(), remote_pid, child.id())));
    let status = child.wait()?;
    if let Some(w) = watch {
        w.abort();
    }
    for t in out.into_iter().chain(err) {
        let _ = t.join();
    }
    Ok(status)
}

/// Stop the command over there, then ssh, when this command is stopped.
/// Without a terminal nothing tells the other end that the caller went: a
/// `sim boot --wait` there went on waiting, holding its lock, for twenty
/// minutes after the caller had been stopped. The outputs are still
/// brought back and the staging removed afterwards. A caller killed
/// outright (SIGKILL) or a network that drops leaves the command running
/// until it ends by itself.
async fn end_on_signal(
    host: String,
    remote: std::sync::Arc<std::sync::atomic::AtomicU32>,
    ssh: u32,
) {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
        signal(SignalKind::hangup()),
    ) else {
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
        _ = hup.recv() => {}
    }
    STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
    let pid = remote.load(std::sync::atomic::Ordering::SeqCst);
    if pid != 0 {
        let _ = tokio::task::spawn_blocking(move || end_remote(&host, pid)).await;
    }
    let Ok(ssh) = i32::try_from(ssh) else {
        return;
    };
    // SAFETY: a plain kill(2) of the ssh this process started and still waits for
    unsafe {
        libc::kill(ssh, libc::SIGTERM);
    }
}

/// `line` with each staged path, as the other machine names it (under its
/// home, or from it), replaced by the path given here.
fn said_here(line: &str, swaps: &[(String, String)]) -> String {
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

fn stage_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{}-{nanos}", std::process::id())
}

/// Where each path goes on the other machine, under `base` (relative to
/// its home).
fn stage(files: &[File<'_>], base: &str) -> Result<Vec<Staged>, String> {
    let mut out = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let local = host_files::path_of(f);
        let name = local
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("{} names no file", local.display()))?;
        let slot = format!("{base}/{n}");
        let staged = match f {
            File::Input(p) => {
                if !p.exists() {
                    return Err(format!("{} does not exist here", p.display()));
                }
                // a directory is sent as itself, inside the slot
                Staged {
                    remote: format!("{slot}/{name}"),
                    send: Some((p.to_path_buf(), format!("{slot}/"))),
                    local,
                    output: false,
                }
            }
            File::Flow(p) => {
                let dir = flow_dir(p)?;
                outside_refs(p)?;
                Staged {
                    remote: format!("{slot}/{name}"),
                    send: Some((
                        PathBuf::from(format!("{}/", dir.display())),
                        format!("{slot}/"),
                    )),
                    local,
                    output: false,
                }
            }
            File::Output(_) => Staged {
                remote: format!("{slot}/{name}"),
                send: None,
                local,
                output: true,
            },
        };
        out.push(staged);
    }
    Ok(out)
}

fn flow_dir(flow: &Path) -> Result<PathBuf, String> {
    if !flow.is_file() {
        return Err(format!("{} does not exist here", flow.display()));
    }
    Ok(flow
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf))
}

/// Refuse a flow that refers to a file outside its own directory: only
/// that directory is sent.
fn outside_refs(flow: &Path) -> Result<(), String> {
    let text =
        std::fs::read_to_string(flow).map_err(|e| format!("reading {}: {e}", flow.display()))?;
    match escaping_ref(&text) {
        Some(line) => Err(format!(
            "{} refers to a file outside its directory ({line}); only its directory \
             is sent to the other machine",
            flow.display()
        )),
        None => Ok(()),
    }
}

/// The first line of a flow naming a path that leaves the flow's directory.
fn escaping_ref(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|l| {
        !l.starts_with('#')
            && l.split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .any(|w| w.starts_with("../") || (w.starts_with('/') && w.len() > 1))
    })
}

/// `argv` with each staged path replaced by where it is over there, and
/// `--host` taken out.
fn rewrite(argv: &[String], staged: &[Staged]) -> Vec<String> {
    let swap = |v: &str| -> String {
        staged
            .iter()
            .find(|s| s.local.as_os_str() == v)
            .map_or_else(|| v.to_owned(), |s| s.remote.clone())
    };
    let mut out = Vec::new();
    let mut skip = false;
    for a in argv {
        if skip {
            skip = false;
            continue;
        }
        if a == "--host" {
            skip = true;
            continue;
        }
        if a.starts_with("--host=") {
            continue;
        }
        match a.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                out.push(format!("{flag}={}", swap(value)))
            }
            _ => out.push(swap(a)),
        }
    }
    out
}

/// `SMIX_*` settings that mean the same on the other machine, and each
/// variable a bare `--env KEY` names, so its value travels as the
/// variable and not on the command line. Paths of this one and
/// `SMIX_HOST` itself stay here.
fn forwarded_env(args: &[String]) -> Vec<(String, String)> {
    let named = bare_env_names(args);
    std::env::vars()
        .filter(|(k, _)| keeps(k) || named.contains(k))
        .collect()
}

/// The variables a command takes a value from by name: `--env KEY` and
/// `--child-env KEY` without a value, and every `--text-env VAR`.
fn bare_env_names(args: &[String]) -> Vec<String> {
    const NAMING: [&str; 3] = ["--env", "--child-env", "--text-env"];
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

fn verb(cmd: &crate::Cmd) -> String {
    let mut v: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .take(2)
        .collect();
    if v.is_empty() {
        v.push(
            format!("{cmd:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_lowercase(),
        );
    }
    v.join(" ")
}

/// The shell line run over there: the settings, the version check, and the
/// command, under `bench-lock heavy` where the machine has it. The command
/// runs in the background with this ssh's input, so its process id can be
/// said first ([`PID_LINE`]) for [`end_remote`] to stop it by.
fn remote_script(
    args: &[String],
    env: &[(String, String)],
    until: &str,
    prelude: &str,
    locked: bool,
    before: Option<&str>,
) -> String {
    let exports: String = env
        .iter()
        .map(|(k, v)| format!("export {k}={}; ", quote(v)))
        .collect();
    let line: Vec<String> = args.iter().skip(1).map(|a| quote(a)).collect();
    let ours = env!("CARGO_PKG_VERSION");
    format!(
        "cd \"$HOME\" && {exports}S=\"${{SMIX_HOST_SMIX:-smix}}\"; \
         export SMIX_WORKSPACE=\"$HOME/{WORKSPACE}\"; mkdir -p \"$SMIX_WORKSPACE/.smix\"; \
         v=$($S --version 2>/dev/null); \
         [ \"$v\" = \"smix {ours}\" ] || echo \"note: $(hostname -s) runs ${{v:-no smix}}, this is smix {ours}\" >&2; \
         {prelude}exec 3<&0; \
         if [ {locked} = 1 ] && [ -x /usr/local/bin/bench-lock ]; then \
         /usr/local/bin/bench-lock heavy --until {until} \"$S\" {cmd} <&3 & \
         else \"$S\" {cmd} <&3 & fi; \
         c=$!; echo \"{PID_LINE}$c\" >&2; {before}wait \"$c\"",
        until = until,
        prelude = prelude,
        cmd = line.join(" "),
        locked = u8::from(locked),
        before = before.unwrap_or(""),
    )
}

/// A `bench-lock hold` declared for as long as a booted device stays up,
/// started beside its `sim boot`: it locks nothing and holds nobody up, and
/// says on that machine whose running simulator this is (its UDID in the
/// declaration), for whoever looks after the machine's simulators. A
/// `heavy` kept for a device's whole life held a queued benchmark, and
/// every job behind it, for as long. The watch looks every 5 s for the
/// device to come up (while the boot runs, for its own wait and 15 minutes
/// more at most), then
/// declares the hold and looks every 30 s until the device is no longer
/// listed as running, whoever shut it down. Detached from this ssh session
/// on purpose; on a machine without `bench-lock` it is not started, and a
/// device that already has one gets no second.
fn keep_while_up(device: &str, wait_secs: u64) -> String {
    let up = "${SMIX_HOST_SMIX:-smix} sim list 2>/dev/null | awk -v id=\"$1\" '$1 == id && / (Booted|device) / {f=1} END {exit !f}'";
    let watch = format!(
        "dev=\"$0\"; boot=\"$1\"; mark=\"smix keeps $dev up\"; left={limit}; \
         up() {{ {up}; }}; \
         while [ \"$left\" -gt 0 ]; do \
           id=$(${{SMIX_HOST_SMIX:-smix}} sim resolve \"$dev\" 2>/dev/null | tail -1); \
           [ -n \"$id\" ] && up \"$id\" && break; \
           kill -0 \"$boot\" 2>/dev/null || break; \
           sleep 5; left=$((left - 5)); \
         done; \
         [ -n \"$id\" ] && up \"$id\" || exit 0; \
         /usr/local/bin/bench-lock status 2>/dev/null | grep -qF \"$mark\" && exit 0; \
         exec /usr/local/bin/bench-lock hold --until \"$mark ($id)\" sh -c {loop} keeper \"$id\"",
        limit = wait_secs + 900,
        loop = quote(&format!("while {up}; do sleep 30; done")),
    );
    format!(
        "if [ -x /usr/local/bin/bench-lock ]; then \
         nohup sh -c {watch} {dev} \"$c\" </dev/null >/dev/null 2>&1 & \
         fi; ",
        watch = quote(&watch),
        dev = quote(device),
    )
}

/// A boot over there in two steps: the wait for room first, holding no
/// lock (a waiting holder keeps a queued benchmark, and everything behind
/// it, waiting too), then the boot itself under `bench-lock heavy`, so a
/// benchmark measuring or queued there holds the boot back rather than the
/// boot landing in its measurement. The lock's note names the device's
/// UDID or serial and who asked (`SMIX_LEASE_HOLDER`, else `SMIX_OWNER`).
/// Returns the shell run before the command and the lock's note.
fn boot_steps(device: &str, wait: u64) -> (String, String) {
    let dev = quote(device);
    let prelude = format!(
        "export SMIX_BOOT_LOCKED=1; u=$(\"$S\" sim resolve {dev} 2>/dev/null | tail -1); \
         \"$S\" sim budget --for {dev} --wait {wait} >&2 || exit $?; "
    );
    let until = format!(
        "\"smix boots {} (${{u:-starting}}) for ${{SMIX_LEASE_HOLDER:-${{SMIX_OWNER:-someone}}}}\"",
        device.replace(['"', '$', '`', '\\'], "")
    );
    (prelude, until)
}

/// Where commands sent with `--host` keep the runner state a workspace
/// holds (`.smix/`), under the other machine's home: one place, kept from
/// one command to the next, as `runner up`, `tap` and `runner down` share it.
const WORKSPACE: &str = ".local/share/smix/host-workspace";

/// The line the remote script says its command's process id on, first,
/// on standard error; kept from the caller.
const PID_LINE: &str = "smix-host-pid ";

/// Stop the command running over there, and what it started.
fn end_remote(host: &str, pid: u32) {
    let script = format!(
        "t() {{ for k in $(pgrep -P \"$1\"); do t \"$k\"; done; kill \"$1\" 2>/dev/null; }}; t {pid}"
    );
    let _ = ssh(host).arg(script).stdin(Stdio::null()).status();
}

/// `s` as one word for a POSIX shell.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r#"'"'"'"#))
}

fn parent_of(remote: &str) -> &str {
    remote.rsplit_once('/').map_or(remote, |(d, _)| d)
}

fn ssh(host: &str) -> Command {
    let mut c = Command::new("ssh");
    c.args(["-o", "BatchMode=yes", host]);
    c
}

fn rsync(from: &str, to: &str) -> Result<(), String> {
    let out = Command::new("rsync")
        .args(["-a", from, to])
        .output()
        .map_err(|e| format!("could not start rsync: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Copy each output the command wrote back to the path it was given. One
/// the command did not write (it failed first) is left alone: its own
/// error has said why.
fn bring_back(host: &str, staged: &[Staged]) {
    for s in staged.iter().filter(|s| s.output) {
        let exists = ssh(host)
            .arg(format!("test -e \"$HOME/{}\"", s.remote))
            .status()
            .is_ok_and(|st| st.success());
        if !exists {
            continue;
        }
        if let Some(dir) = s.local.parent().filter(|d| !d.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(dir);
        }
        // a directory comes back as its contents into the path given
        let from = format!("{host}:{}/", s.remote);
        let file = format!("{host}:{}", s.remote);
        let is_dir = ssh(host)
            .arg(format!("test -d \"$HOME/{}\"", s.remote))
            .status()
            .is_ok_and(|st| st.success());
        let result = if is_dir {
            rsync(&from, &format!("{}/", s.local.display()))
        } else {
            rsync(&file, &s.local.to_string_lossy())
        };
        if let Err(why) = result {
            eprintln!(
                "warning: --host: {} was written there and not brought back: {why}",
                s.local.display()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(local: &str, remote: &str) -> Staged {
        Staged {
            local: PathBuf::from(local),
            remote: remote.into(),
            send: None,
            output: false,
        }
    }

    #[test]
    fn host_goes_and_staged_paths_are_swapped_in_every_spelling() {
        let argv: Vec<String> = [
            "smix",
            "--host",
            "mini2",
            "sim",
            "install",
            "02",
            "build/App.app",
            "--out=shot.png",
            "--host=x",
        ]
        .map(String::from)
        .to_vec();
        let staged = [
            st("build/App.app", "s/0/App.app"),
            st("shot.png", "s/1/shot.png"),
        ];
        assert_eq!(
            rewrite(&argv, &staged),
            [
                "smix",
                "sim",
                "install",
                "02",
                "s/0/App.app",
                "--out=s/1/shot.png"
            ]
        );
    }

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
    fn a_boot_s_own_wait_is_left_out_under_the_lock() {
        let argv: Vec<String> = [
            "smix", "sim", "boot", "x", "--wait", "600", "--cold", "--wait=5",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            crate::boot_lock::without_wait(argv),
            ["smix", "sim", "boot", "x", "--cold"]
        );
        let (prelude, until) = boot_steps("qip-insight-01", 600);
        assert!(
            prelude.contains("sim budget --for 'qip-insight-01' --wait 600"),
            "{prelude}"
        );
        assert!(
            until.contains("smix boots qip-insight-01 (${u:-starting})"),
            "{until}"
        );
    }

    #[test]
    fn a_word_is_quoted_whole() {
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), r#"'it'"'"'s'"#);
        assert_eq!(quote(""), "''");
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
        assert!(!keeps("SMIX_MACHINE_DIR"));
        assert!(!keeps("SMIX_SIMS_JSON"));
        assert!(!keeps("SMIX_WORKSPACE"));
        assert!(!keeps("HOME"));
    }

    #[test]
    fn a_flow_reaching_outside_its_directory_is_named() {
        assert_eq!(escaping_ref("- runFlow: sub/login.yaml\n"), None);
        assert_eq!(
            escaping_ref("- runFlow: ../shared/login.yaml\n"),
            Some("- runFlow: ../shared/login.yaml")
        );
        assert!(escaping_ref("- addMedia: \"/Users/me/a.png\"\n").is_some());
        assert_eq!(escaping_ref("# see ../notes\n- tapOn: \"a / b\"\n"), None);
    }
}
