use super::*;

/// One bring-up: spawn `xcodebuild`, write the handles down, and wait
/// for a runner that can actually be driven.
///
/// Extracted so it can be run twice — once asking the runner to launch
/// the app, and if that never finishes, once with the app already in
/// front of it. Nothing about a single attempt changed in the move.
#[allow(
    clippy::too_many_arguments,
    reason = "A bring-up attempt needs the chosen target, project, lease and attachment options"
)]
pub(crate) fn one_bring_up(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    target: RunnerTarget<'_>,
    record_enabled: bool,
    supervise: bool,
    attach_without_relaunch: bool,
    timeout_secs: u64,
) -> Result<Attempt, String> {
    let (mut child, pid, log, is_cold) = spawn_xcodebuild(
        ledger,
        root,
        udid,
        port,
        bundle,
        runner_project,
        target,
        record_enabled,
        attach_without_relaunch,
        timeout_secs,
    )?;
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(timeout_secs));
    // Heartbeat every 30 s during a cold rebuild so anyone watching
    // stdout sees progress instead of a stall.
    let started_at = std::time::Instant::now();
    let launched_after = std::time::SystemTime::now();
    let mut last_heartbeat = started_at;
    // Said once, the moment it is known — not saved for the timeout.
    // Whoever is watching can act on it while the wait is still running,
    // and xcodebuild picks up where it left off once they do.
    let mut announced_block = false;
    // Why the last otherwise-healthy poll was not good enough. Kept so
    // the timeout can say "the server came up and the session never did"
    // instead of "never became healthy", which would be false.
    let mut last_session_gap: Option<String> = None;
    loop {
        let look = deadline.look();
        if !announced_block && let Some(blocked) = device_preflight_block(&log) {
            println!("runner up: waiting on the device — {blocked}");
            use std::io::Write;
            let _ = std::io::stdout().flush();
            announced_block = true;
        }
        if is_cold && last_heartbeat.elapsed() >= std::time::Duration::from_secs(30) {
            let elapsed_s = started_at.elapsed().as_secs();
            println!("runner up: xcodebuild still working ({elapsed_s}s elapsed)");
            use std::io::Write;
            let _ = std::io::stdout().flush();
            last_heartbeat = std::time::Instant::now();
        }
        if let Ok(Some(status)) = child.try_wait() {
            forget_runner_row(ledger, udid);
            let app = bundle
                .zip(crate::launch_crash::reports_dir())
                .and_then(|(b, dir)| crate::launch_crash::explain(&dir, b, launched_after))
                .map(|why| format!("{why}\n\n"))
                .unwrap_or_default();
            return Err(format!(
                "{app}xcodebuild exited early ({status}) — {}",
                crate::runner_log::early_exit(&log, 25)
            ));
        }
        // health-decider: whether the bring-up is finished — which has to
        // mean a flow can run, not that a socket answers. The Android
        // runner has asked its own version of this since the round a
        // crashed instrumentation answered /health perfectly and every
        // tree came back with nothing in it.
        let ready = health_ok(port)
            && match probe_session_for(port, bundle).unusable_because() {
                None => true,
                Some(why) => {
                    // The server answers before the app is bound. Waiting
                    // is the right thing here — the loop is already a
                    // wait — and returning would hand back a runner that
                    // answers 200 and drives nothing.
                    last_session_gap = Some(why.to_string());
                    false
                }
            };
        if ready {
            return confirm_ready(ledger, root, udid, port, pid, runner_project, supervise);
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    stop_unhealthy(ledger, udid, &mut child, timeout_secs)?;
    // Lead with the reason when the device itself said one. A timeout
    // whose log ends in "Unlock panda's iphone to Continue" is not a
    // timeout anyone needs 25 lines of build transcript to understand.
    if let Some(blocked) = device_preflight_block(&log) {
        return Err(format!(
            "the device never became ready, so the runner never started: {blocked}\n\
             xcodebuild waits for this rather than failing, so it sat for \
             {timeout_secs}s — sent SIGINT. Clear it and run the same command again."
        ));
    }
    Ok(Attempt::TimedOut { last_session_gap })
}

#[allow(
    clippy::too_many_arguments,
    reason = "The spawned xcodebuild must use the same target, project, log and lease as its bring-up attempt"
)]
fn spawn_xcodebuild(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    bundle: Option<&str>,
    runner_project: Option<&Path>,
    target: RunnerTarget<'_>,
    record_enabled: bool,
    attach_without_relaunch: bool,
    timeout_secs: u64,
) -> Result<(std::process::Child, u32, PathBuf, bool), String> {
    let project = resolve_runner_project(root, runner_project)?;
    let runner_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&runner_dir).map_err(|e| format!("mkdir .smix/runner: {e}"))?;
    let log = runner_dir.join(format!("runner-{udid}.log"));
    let log_file =
        std::fs::File::create(&log).map_err(|e| format!("create {}: {e}", log.display()))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("clone log handle: {e}"))?;

    let mut cmd = std::process::Command::new("xcodebuild");
    cmd.args(xcodebuild_argv_for(&project, udid, target))
        .envs(runner_env(
            bundle,
            record_enabled,
            port,
            attach_without_relaunch,
        ))
        .stdin(std::process::Stdio::null())
        .stdout(log_file)
        .stderr(log_err);
    // Own process group so the session outlives this CLI invocation and a
    // ctrl-C on smix doesn't tear the runner down implicitly.
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    // The pipe first, on a phone.
    //
    // The runner listens on the *device's* loopback, so without this the
    // health probe below dials a port on the Mac that nothing is on. The
    // failure would read as "the runner never became healthy", which is
    // both wrong and the most expensive kind of wrong — it sends whoever
    // reads it into the runner logs rather than at the missing pipe.
    if matches!(target, RunnerTarget::Physical { .. }) {
        let fwd_pid = spawn_forwarder(root, udid, port)?;
        println!("runner up: port forward {port} -> device (pid {fwd_pid})");
    }

    let mut child = cmd.spawn().map_err(|e| format!("spawn xcodebuild: {e}"))?;
    let pid = child.id();

    if let Err(e) = record_runner_lease(ledger, udid, port, pid, bundle, &log) {
        return Err(crate::runner_rows::abandon(&mut child, &e));
    }

    // Detect cold vs warm rebuild by inspecting whether the per-udid
    // derived-data dir is already populated. Cold rebuilds after a
    // version bump can take 5-10 min (full swift stdlib copy + linker +
    // code sign). Print an explicit banner so callers know to budget the
    // wait and don't set a spawnSync timeout too aggressively.
    let derived_dir = root.join(format!(".smix/runner/derived-data-{udid}"));
    let is_cold = !derived_dir.is_dir()
        || std::fs::read_dir(&derived_dir)
            .map(|mut d| d.next().is_none())
            .unwrap_or(true);
    if is_cold {
        println!(
            "runner starting: udid={udid} port={port} pid={pid} \
             — COLD REBUILD expected up to 10 minutes (first run after \
             upgrade compiles the XCUITest bundle for smix {}). \
             Log: {}. Timeout {timeout_secs}s.",
            env!("CARGO_PKG_VERSION"),
            log.display()
        );
    } else {
        println!(
            "runner starting: udid={udid} port={port} pid={pid} \
             (warm rebuild ~3 s expected; log {}, timeout {timeout_secs}s — \
             a timeout is retried once with the app already in front, so the \
             worst case is twice that)",
            log.display()
        );
    }
    Ok((child, pid, log, is_cold))
}

fn confirm_ready(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    pid: u32,
    runner_project: Option<&Path>,
    supervise: bool,
) -> Result<Attempt, String> {
    // Version-mismatch gate. Ask the runner what version it
    // thinks it is; if it disagrees with the CLI, refuse boot
    // with an actionable message. This is the last line of
    // defense against CLI-vs-runner drift silently no-oping CLI
    // patches — if `ensure_installed_runner_synced` failed for
    // any reason (unwritable XDG dir, custom
    // SMIX_RUNNER_PROJECT, stale supervisor cache), this check
    // catches it before the user runs into a mysterious 404.
    let cli_version = env!("CARGO_PKG_VERSION");
    // Set when the wire-schema branch has already announced the
    // runner, so the version branch below does not say it twice.
    let mut wire_reported = false;
    // Ask about the wire before asking about the version. A runner
    // that has been up across a CLI upgrade is not a problem unless
    // the shape between them moved, and demanding identical semvers
    // called every such runner broken.
    let theirs = health_wire_schemas(port);
    if !theirs.is_empty() {
        match smix_runner_wire::negotiate_wire_schema(
            smix_runner_wire::WIRE_SCHEMA_SUPPORTED,
            &theirs,
        ) {
            Some(schema) => {
                let v = health_runner_version(port).unwrap_or_default();
                println!(
                    "runner up: http://localhost:{port}/health = 200 \
                     (runner v{v}, wire schema {schema})"
                );
                // Deliberately not returning here.
                //
                // It used to, and that quietly disabled
                // `--supervise` for every runner new enough to
                // report a wire schema — which is all of them. The
                // sidecar block lives at the end of this branch,
                // and returning from the middle skipped it: the
                // flag was accepted, nothing was spawned, and
                // nothing said so.
                wire_reported = true;
            }
            None => {
                crate::runner_stop::stop(pid, std::time::Duration::from_secs(30))?;
                forget_runner_row(ledger, udid);
                let ours = smix_runner_wire::WIRE_SCHEMA_SUPPORTED;
                return Err(format!(
                    "no wire schema in common: this CLI speaks {ours:?} and the \
                     running SmixRunner speaks {theirs:?}. Nothing they could say \
                     to each other would mean the same thing. Fix: \
                     `smix runner install --force` to re-extract the runner \
                     sources this CLI ships with, then retry `smix runner up`."
                ));
            }
        }
    }
    match health_runner_version(port) {
        Some(v) if v == cli_version => {
            if !wire_reported {
                println!("runner up: http://localhost:{port}/health = 200 (runner v{v})");
            }
        }
        Some(v) => {
            crate::runner_stop::stop(pid, std::time::Duration::from_secs(30))?;
            forget_runner_row(ledger, udid);
            return Err(format!(
                "runner version mismatch: CLI is v{cli_version} but the \
                 running SmixRunner reports v{v}. This means the on-disk \
                 runner project used by xcodebuild is out of sync with the \
                 installed CLI — the v1.0.4-v1.0.9 distribution gap the \
                 v1.0.10 auto-sync closes. Fix: `smix runner install --force` \
                 to re-extract the embedded runner sources, then retry \
                 `smix runner up`. If you're using an explicit \
                 --runner-project / $SMIX_RUNNER_PROJECT, either update \
                 that path to a v{cli_version} runner or drop the override."
            ));
        }
        None => {
            // Older runner (legacy `{\"ok\":true}` body).
            // Don't refuse boot — that would break every user
            // who has an older runner they haven't re-installed.
            // Warn instead. On next `runner install`/upgrade the
            // warning goes away.
            eprintln!(
                "runner up: warning — runner /health returned legacy body \
                 (no `runnerVersion` field). This runner predates v1.0.10 \
                 and cannot self-report its version. If you see missing \
                 routes (e.g. `/session/open` 404), run \
                 `smix runner install --force` to sync sources to v{cli_version}."
            );
            println!("runner up: http://localhost:{port}/health = 200 (legacy body)");
        }
    }
    // Sidecar mode.
    if supervise {
        match spawn_supervisor(root, udid, port, runner_project) {
            Ok(sup_pid) => {
                // The supervisor row sits beside the runner row in
                // this device's lease; `runner down` reads it from
                // there and stops the sidecar first.
                record_supervisor_lease(ledger, udid, sup_pid)?;
                println!(
                    "runner supervise: spawned pid={sup_pid} \
                     (log: .smix/runner/supervise-{udid}.log)"
                );
            }
            Err(e) => {
                eprintln!(
                    "runner supervise: spawn failed: {e} — runner \
                     is up but no sidecar attached"
                );
            }
        }
    }
    Ok(Attempt::Up)
}

/// What the device is waiting for, if `xcodebuild` said so.
///
/// A locked phone does not fail a build — it parks it. `xcodebuild`
/// writes `Run Destination Preflight: The destination is not ready` and
/// then waits, so a caller polling `/health` sees nothing at all until
/// the timeout, and the one sentence that would have taken a second to
/// act on ("Unlock panda's iphone to Continue") stays in a file nobody
/// was told to open.
fn device_preflight_block(log: &Path) -> Option<String> {
    let text = std::fs::read_to_string(log).ok()?;
    if !text.contains("Run Destination Preflight") {
        return None;
    }
    // `NSLocalizedRecoverySuggestion=` carries the sentence written for
    // a person; the quoted error description is the terse version.
    let suggestion = text.find("NSLocalizedRecoverySuggestion=").map(|at| {
        let rest = &text[at + "NSLocalizedRecoverySuggestion=".len()..];
        let end = rest.find(", DVT").or_else(|| rest.find('\n')).unwrap_or(0);
        rest[..end].trim().to_string()
    });
    suggestion
        .filter(|s| !s.is_empty())
        .or_else(|| Some("the destination is not ready".to_string()))
}

/// Spawn the supervisor as a detached child process after
/// `runner up --supervise`. Redirects stdout/stderr to
/// `.smix/runner/supervise-<UDID>.log`. Uses its own process group so
/// a ctrl-C on the CLI doesn't tear the supervisor down. Returns the
/// child pid on success.
/// Spawn a process whose only job is to hold a port forwarder open.
///
/// The forwarder is a listener living inside a process, and `runner up`
/// exits as soon as the runner is healthy — so a forwarder started here
/// would die seconds later, taking the only route to the device's runner
/// with it. Same shape as the supervisor sidecar, and for the same
/// reason: what must outlive the command has to be its own process.
///
/// Returns the child's pid so the ledger can record something a later
/// teardown can find and stop.
fn spawn_forwarder(root: &Path, udid: &str, port: u16) -> Result<u32, String> {
    let runner_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&runner_dir).map_err(|e| format!("mkdir .smix/runner: {e}"))?;
    let log = runner_dir.join(format!("forward-{udid}.log"));
    let log_file =
        std::fs::File::create(&log).map_err(|e| format!("create {}: {e}", log.display()))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("clone forward log handle: {e}"))?;

    let self_exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut cmd = std::process::Command::new(&self_exe);
    cmd.arg("runner")
        .arg("forward")
        .arg("--device")
        .arg(udid)
        .arg("--device-port")
        .arg(port.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(log_file)
        .stderr(log_err);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own process group: a Ctrl-C in the terminal that ran
        // `runner up` should not take the forwarder with it, any more
        // than it takes the runner.
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("spawn forwarder: {e}"))?;
    let pid = child.id();

    // Wait for the port to answer, and treat not answering as a failure.
    //
    // This used to wait and then report success either way, which is
    // worse than not waiting at all: on 2026-08-06 the forwarder died
    // immediately — it could not resolve the device it was handed — and
    // `runner up` printed `port forward 22097 -> device (pid 30199)`
    // about a process that was already gone, wrote a ledger row for it,
    // and let xcodebuild run for two minutes against a pipe that never
    // existed. A check that cannot fail is decoration.
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(10));
    let mut ready = false;
    loop {
        let look = deadline.look();
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!(
                "the port forwarder exited immediately ({status}). It is a \
                 `smix runner forward --device {udid} --device-port {port}` of its own, and its \
                 output is in {}:\n{}",
                log.display(),
                tail_for_error(&log)
            ));
        }
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !ready {
        let killed = child.kill().err().map_or_else(String::new, |e| {
            format!("\nand the forwarder pid {pid} could not be killed: {e}")
        });
        return Err(format!(
            "the port forwarder never accepted a connection on {port} within 10s. \
             Its output is in {}:\n{}{killed}",
            log.display(),
            tail_for_error(&log)
        ));
    }

    let recorded =
        machine_leases().and_then(|leases| record_forward_lease(&leases, udid, port, pid));
    if let Err(e) = recorded {
        let why = format!("the port forwarder could not be recorded in the device ledger: {e}");
        return Err(crate::runner_rows::abandon(&mut child, &why));
    }
    Ok(pid)
}

/// Last few lines of a log, for putting inside an error message.
///
/// The forwarder's own failure is written there and nowhere else; an
/// error that names a path a person then has to go and open is a worse
/// error than one that quotes it.
fn tail_for_error(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return "  (its log could not be read)".to_string();
    };
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with("kevy:") && !l.trim().is_empty())
        .collect();
    let start = lines.len().saturating_sub(5);
    lines[start..]
        .iter()
        .map(|l| format!("  {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}
