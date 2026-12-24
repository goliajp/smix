use super::*;
use smix_lease::ProcIdentity;

mod attempt_error;
mod forwarder;
mod recorded;
pub use attempt_error::AttemptError;

/// One bring-up: on a phone the port forwarder first, then `xcodebuild`,
/// and a wait for a runner that can actually be driven.
///
/// The pipe first, on a phone. The runner listens on the *device's*
/// loopback, so without it the health probe dials a port on the Mac that
/// nothing is on. The failure would read as "the runner never became
/// healthy", which is both wrong and the most expensive kind of wrong —
/// it sends whoever reads it into the runner logs rather than at the
/// missing pipe.
///
/// `forwarder` is the program run as the port forwarder; `None` is this
/// executable.
#[allow(
    clippy::too_many_arguments,
    reason = "A bring-up attempt needs the chosen target, project, lease and attachment options"
)]
pub(crate) fn attempt_with_its_pipe(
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
    forwarder: Option<&Path>,
) -> Result<Attempt, AttemptError> {
    let forward = match target {
        RunnerTarget::Simulator => None,
        RunnerTarget::Physical { .. } => Some(
            forwarder::spawn(ledger, root, udid, port, forwarder)
                .map_err(AttemptError::Forwarder)?,
        ),
    };
    let attempt = one_bring_up(
        ledger,
        root,
        udid,
        port,
        bundle,
        runner_project,
        target,
        record_enabled,
        supervise,
        attach_without_relaunch,
        timeout_secs,
    );
    forwarder::unless_up(ledger, udid, forward, attempt)
}

/// Spawn `xcodebuild`, write the handles down, and wait for the runner.
///
/// Extracted so it can be run twice — once asking the runner to launch
/// the app, and if that never finishes, once with the app already in
/// front of it.
#[allow(
    clippy::too_many_arguments,
    reason = "A bring-up attempt needs the chosen target, project, lease and attachment options"
)]
fn one_bring_up(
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
) -> Result<Attempt, AttemptError> {
    let (mut child, proc, log, is_cold) = spawn_xcodebuild(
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
        if let Err(refused) = smix_lease::reach::allowed(udid) {
            // ended at once: an interrupt would have it close its session on
            // the phone first
            let _ = child.kill();
            let _ = child.wait();
            forget_runner_row(ledger, udid, &proc);
            let ended = Some(child.id());
            return Err(AttemptError::Refused { refused, ended });
        }
        if !announced_block && let Some(blocked) = crate::device_build_log::preflight_block(&log) {
            println!("runner up: waiting on the device — {blocked}");
            announced_block = true;
        }
        if is_cold && last_heartbeat.elapsed() >= std::time::Duration::from_secs(30) {
            let elapsed_s = started_at.elapsed().as_secs();
            println!("runner up: xcodebuild still working ({elapsed_s}s elapsed)");
            last_heartbeat = std::time::Instant::now();
        }
        if let Ok(Some(status)) = child.try_wait() {
            forget_runner_row(ledger, udid, &proc);
            return Err(AttemptError::exited(&log, status, udid, target, || {
                bundle
                    .zip(crate::launch_crash::reports_dir())
                    .and_then(|(b, dir)| crate::launch_crash::explain(&dir, b, launched_after))
            }));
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
            return confirm_ready(ledger, root, udid, port, proc, runner_project, supervise);
        }
        if deadline.passed_by(look) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    stop_unhealthy(ledger, udid, port, &mut child, &proc, timeout_secs)?;
    // Lead with the reason when the device itself said one. A timeout
    // whose log ends in "Unlock panda's iphone to Continue" is not a
    // timeout anyone needs 25 lines of build transcript to understand.
    if let Some(blocked) = crate::device_build_log::preflight_block(&log) {
        return Err(AttemptError::DeviceNotReady {
            blocked,
            timeout_secs,
        });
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
) -> Result<(std::process::Child, ProcIdentity, PathBuf, bool), AttemptError> {
    let project = resolve_runner_project(root, runner_project)?;
    let runner_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&runner_dir).map_err(AttemptError::RunnerDir)?;
    let log = runner_dir.join(format!("runner-{udid}.log"));
    let log_file = std::fs::File::create(&log).map_err(|error| AttemptError::Log {
        path: log.clone(),
        error,
    })?;
    let log_err = log_file.try_clone().map_err(AttemptError::LogHandle)?;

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
    smix_lease::reach::allowed(udid).map_err(|refused| AttemptError::Refused {
        refused,
        ended: None,
    })?;
    let mut child = cmd.spawn().map_err(AttemptError::Spawn)?;
    let pid = child.id();

    let proc = recorded::record(ledger, udid, port, &mut child, bundle, &log, target)?;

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
    Ok((child, proc, log, is_cold))
}

fn confirm_ready(
    ledger: &smix_lease::store::LeaseDir,
    root: &Path,
    udid: &str,
    port: u16,
    runner: ProcIdentity,
    runner_project: Option<&Path>,
    supervise: bool,
) -> Result<Attempt, AttemptError> {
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
                stop_started(ledger, udid, port, &runner)?;
                return Err(AttemptError::NoCommonWire {
                    ours: smix_runner_wire::WIRE_SCHEMA_SUPPORTED,
                    theirs,
                });
            }
        }
    }
    let said = health_runner_version(port);
    // a refused request reads like a runner too old to say its version
    may_go_on(ledger, udid, &runner)?;
    match said {
        Some(v) if v == cli_version => {
            if !wire_reported {
                println!("runner up: http://localhost:{port}/health = 200 (runner v{v})");
            }
        }
        Some(v) => {
            stop_started(ledger, udid, port, &runner)?;
            return Err(AttemptError::VersionMismatch {
                cli: cli_version,
                runner: v,
            });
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
                record_supervisor_lease(ledger, udid, sup_pid).map_err(|why| {
                    AttemptError::Left {
                        error: Box::new(AttemptError::Ledger(why)),
                        left: crate::left::Left::SupervisorUnrecorded {
                            udid: udid.to_string(),
                            port,
                            sup_pid,
                        },
                    }
                })?;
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
    Ok(Attempt::Up { runner })
}

/// End the runner this bring-up started when `udid` may not be reached any
/// more: at once, since an interrupt would have it close its session on the
/// phone first.
fn may_go_on(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    runner: &ProcIdentity,
) -> Result<(), AttemptError> {
    let Err(refused) = smix_lease::reach::allowed(udid) else {
        return Ok(());
    };
    crate::runner::signal(runner.pid, "-KILL").map_err(AttemptError::Stop)?;
    forget_runner_row(ledger, udid, runner);
    Err(AttemptError::Refused {
        refused,
        ended: Some(runner.pid),
    })
}

/// Stop the runner this bring-up started and drop its row.
fn stop_started(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    port: u16,
    runner: &ProcIdentity,
) -> Result<(), AttemptError> {
    may_go_on(ledger, udid, runner)?;
    crate::runner_stop::stop_recorded(udid, port, runner.pid).map_err(AttemptError::Stop)?;
    forget_runner_row(ledger, udid, runner);
    Ok(())
}

/// Stop a runner that never became healthy, then drop its row. Gone
/// before the row goes: the caller retries with a second xcodebuild on
/// the same device, and this one would outlive it unrecorded.
fn stop_unhealthy(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    port: u16,
    child: &mut std::process::Child,
    proc: &ProcIdentity,
    timeout_secs: u64,
) -> Result<(), AttemptError> {
    let pid = child.id();
    stop_started(ledger, udid, port, proc)?;
    let reaped = child.try_wait();
    reaped.map(drop).map_err(|error| AttemptError::NotReaped {
        pid,
        timeout_secs,
        error,
    })
}
