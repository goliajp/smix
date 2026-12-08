use super::*;

/// Drop this device's runner row after a bring-up that did not finish.
/// Reported rather than discarded: a stale row makes the next `up`
/// believe a runner is already there.
/// Stop a runner that never became healthy, then drop its row. Gone
/// before the row goes: the caller retries with a second xcodebuild on
/// the same device, and this one would outlive it unrecorded.
pub(crate) fn stop_unhealthy(
    ledger: &smix_lease::store::LeaseDir,
    udid: &str,
    child: &mut std::process::Child,
    timeout_secs: u64,
) -> Result<(), String> {
    let pid = child.id();
    crate::runner_stop::stop(pid, std::time::Duration::from_secs(30))?;
    let reaped = child.try_wait();
    forget_runner_row(ledger, udid);
    reaped.map(drop).map_err(|e| {
        format!(
            "the runner (pid {pid}) never became healthy within {timeout_secs}s and \
             was stopped, but reaping it failed: {e}"
        )
    })
}

pub(crate) fn forget_runner_row(ledger: &smix_lease::store::LeaseDir, udid: &str) {
    let sample = smix_lease::Resource::Runner {
        port: 0,
        proc: smix_lease::store::identify_self(),
        bundle: None,
        log: None,
    };
    if let Err(e) = smix_lease::store::drop_resource_kind(ledger, udid, &sample) {
        eprintln!("runner: the ledger still holds a runner row for {udid}: {e}");
    }
}

/// PIDs of `xcodebuild` runner sessions driving the sim that holds
/// `port`, with no state handle of our own to go on.
///
/// This used to be `pkill -f "xcodebuild.*SmixRunner"`, which matches on
/// the process name and so reached every runner on the machine. `smix`
/// supports several at once — `--parallel` and federation both depend on
/// it — and a teardown pinned to one port killed a resident runner on
/// another, belonging to someone else.
///
/// A session that is not answering on this port is not found here, and
/// that is the trade: an unrecorded, wedged runner now has to be stopped
/// by hand rather than by a sweep that could not tell whose it was.
fn unrecorded_sessions_on(port: u16) -> Vec<u32> {
    // Reads the same survey `smix runner list` reads. It used to run
    // its own `lsof` and its own `pgrep`, which meant two answers to
    // "what counts as a smix runner process" — and two answers drift.
    // The machine root had six copies of its own question and three of
    // them did not consult XDG_DATA_HOME.
    crate::runner_view::listeners()
        .into_iter()
        .filter(|l| l.port == port)
        .filter_map(|l| l.session_pid)
        .collect()
}

/// What to do about runner sessions the device ledger has no record of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unrecorded {
    /// Nothing is holding the port but us.
    None,
    /// Something is, and nobody said to take it down.
    Reported(Vec<u32>),
    /// Something is, and somebody said so.
    Taken(Vec<u32>),
}

/// Decide what a teardown may do to a runner it did not start.
///
/// The ledger is the authority: what is not written down is not this
/// command's to end. `runner up` has said so since C6 — it refuses a
/// port held by a runner the ledger has no record of, rather than killing
/// blindly. `down` did the opposite, quietly, and that is the shape of
/// the 2026-07 incident where a sweep took out another session's runner.
///
/// The fix is not "never" — `up`'s refusal points at `runner down` as the
/// way out, and a guard that leaves someone with no path gets worked
/// around rather than obeyed. It is "not silently": the default reports,
/// and taking it down is something a person says out loud.
#[must_use]
pub fn decide_unrecorded(pids: Vec<u32>, consented: bool) -> Unrecorded {
    if pids.is_empty() {
        Unrecorded::None
    } else if consented {
        Unrecorded::Taken(pids)
    } else {
        Unrecorded::Reported(pids)
    }
}

/// What a teardown says when it will not end a runner it did not start.
///
/// Its own function so the wording can be asserted rather than grepped
/// for: the sentence *is* the deliverable here — a refusal that does not
/// say whose the process might be, or how to proceed, is how a guard
/// turns into an obstacle and then into something people route around.
#[must_use]
pub fn unrecorded_refusal(port: u16, pids: &[u32]) -> String {
    let list = pids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "port {port} is held by a runner the device ledger has no record of \
         (pid {list}), and it is still running.\n\
         It may belong to another session — check before ending it:\n  \
         ps -o lstart=,command= -p {list}\n\
         If it should go, say so:\n  \
         smix runner down --runner-port {port} --include-unrecorded"
    )
}

/// Tear the runner down. SIGINT first — xcodebuild cancels the XCUITest
/// session cleanly via testmanagerd; a hard kill SIGABRTs the runner app
/// and macOS pops a crash-report dialog that steals user focus.
///
/// If the device's lease records a supervisor pid, cascade a SIGTERM to it
/// BEFORE tearing down xcodebuild. Otherwise the sidecar
/// would flap into a `TEST INTERRUPTED` trigger the moment we send
/// SIGINT to xcodebuild and try to re-cycle a runner we just killed.
/// Stop the runner the device ledger records on `port`. A runner on the
/// port that the ledger has no record of is reported, not ended — it may belong to
/// another session, and [`down_including_unrecorded`] is the sanctioned
/// way through when it should go.
pub fn down(port: u16) -> Result<(), DownError> {
    down_with(port, false, false)
}

/// [`down`], and also end any runner on the port the ledger has no
/// record of. The consent lives in the name: only a person typing
/// `--include-unrecorded` is in a position to know the unrecorded
/// session should go, so only the CLI's flag path calls this.
pub fn down_including_unrecorded(port: u16) -> Result<(), DownError> {
    down_with(port, true, false)
}

/// [`down`], and also end a runner whose device a live process other
/// than this one is driving. Only the CLI's `--take-over` calls it: the
/// person who can see whose run it is decides it should end.
pub fn down_taking_over(port: u16, include_unrecorded: bool) -> Result<(), DownError> {
    down_with(port, include_unrecorded, true)
}

fn down_with(port: u16, consent: bool, take_over: bool) -> Result<(), DownError> {
    let mut acted = false;
    let mut problems: Vec<String> = Vec::new();
    // Only the runner recorded on this port. The record used to be one
    // per platform per checkout, read without looking at the port, so
    // `down --runner-port 22087` stopped whichever runner had been
    // brought up last — on 22091, if that was the other simulator's.
    // Read once: the holder check and the teardown act on the same row.
    let leases = machine_leases().map_err(DownError::Refused)?;
    if let Some(st) = crate::holder_gate::ios_gate(&leases, port, take_over)? {
        // Supervisor teardown first. Skip when we are
        // the supervisor calling down() (avoid killing ourselves
        // mid-cycle — the re-entrant case).
        if let Some(sup_pid) = st.supervisor_pid
            && sup_pid != std::process::id()
            && let Some(cmd) = pid_command(sup_pid)?
            && (cmd.contains("smix") || cmd.contains("supervise"))
        {
            println!("stopping supervisor: pid={sup_pid}");
            if let Err(e) = signal(sup_pid, "-TERM") {
                eprintln!("supervisor pid {sup_pid}: {e}");
            }
            let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(5));
            loop {
                let look = deadline.look();
                if pid_command(sup_pid)?.is_none() || deadline.passed_by(look) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if pid_command(sup_pid)?.is_some() {
                eprintln!("supervisor pid {sup_pid} ignored SIGTERM for 5s — SIGKILL");
                if let Err(e) = signal(sup_pid, "-9") {
                    problems.push(format!("supervisor pid {sup_pid} could not be killed: {e}"));
                }
            }
        }
        match pid_command(st.pid)? {
            Some(cmd) if cmd.contains("xcodebuild") => {
                println!("stopping runner: pid={} udid={}", st.pid, st.udid);
                crate::runner_stop::stop(st.pid, std::time::Duration::from_secs(30))?;
                acted = true;
            }
            Some(other) => {
                eprintln!(
                    "stale handle: pid {} is now {:?} (not xcodebuild) — \
                     dropping state without killing",
                    st.pid, other
                );
            }
            None => {
                println!("runner pid {} already gone — dropping stale handle", st.pid);
            }
        }
        // the forwarder, before the ledger row that knows about it is dropped
        match stop_forwards(&leases, &st.udid) {
            Ok(said) => said.iter().for_each(|l| println!("{l}")),
            Err(e) => problems.push(e),
        }
        forget_runner_lease(&leases, &st.udid);
    }

    // Sessions started outside `smix runner up`, narrowed to whoever
    // actually holds this port. Not ours to end on our own say-so.
    match decide_unrecorded(unrecorded_sessions_on(port), consent) {
        Unrecorded::None => {}
        Unrecorded::Taken(pids) => {
            for pid in pids {
                println!("stopping unrecorded runner session on port {port}: pid={pid}");
                match signal(pid, "-INT") {
                    Ok(()) => acted = true,
                    Err(e) => problems.push(format!(
                        "unrecorded runner session on port {port} was not stopped: {e}"
                    )),
                }
            }
        }
        Unrecorded::Reported(pids) => {
            return Err(DownError::Refused(unrecorded_refusal(port, &pids)));
        }
    }

    if acted {
        let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(15));
        loop {
            let look = deadline.look();
            // health-not-a-decider: waits for the port to go quiet after a
            // teardown. A session that is gone is the point here.
            if !health_ok(port) || deadline.passed_by(look) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    // health-not-a-decider: whether anything still answers after the
    // teardown. Nothing is being driven, so there is no session to ask
    // about.
    if health_ok(port) {
        problems.push(format!(
            "port {port} still answers /health after teardown — inspect \
             `pgrep -fl xcodebuild`"
        ));
    }
    if !problems.is_empty() {
        return Err(DownError::Failed(problems.join("\n")));
    }
    println!("runner down: port {port} closed");
    Ok(())
}

/// `smix runner cycle`.
///
/// Reads the current runner state, tears the runner down (SIGINT +
/// wait), and brings it back up on the SAME device + port + bundle. The
/// per-udid derived-data directory (`.smix/runner/derived-data-<udid>/`)
/// is preserved by both [`down`] and [`up`], so the second `xcodebuild
/// test-without-building` boots in ~3 s instead of the ~15 s cold path.
///
/// When the XCTest test-host observes `** TEST INTERRUPTED **`, the
/// safest recovery is to cycle. This verb exposes cycle explicitly, and
/// is also invoked internally by the runner supervisor.
///
/// Errors if no state.json exists — cycle only cycles known runners;
/// use `smix runner up` for a cold start.
pub fn cycle(root: &Path, port: u16, runner_project: Option<&Path>) -> Result<(), String> {
    let st =
        crate::runner_state::find(&machine_leases()?, crate::runner_state::Lookup::Port(port))?
            .ok_or_else(|| {
                format!(
                    "no runner recorded on port {port} — cycle only cycles a known runner; \
             run `smix runner up --device <device> [--app <id>]` for a cold start"
                )
            })?;
    cycle_recorded(root, st, runner_project)
}

/// Cycle the runner a ledger row names — the one `up` already found, so
/// the recovery acts on the record the decision was made about rather
/// than reading a book a second time.
pub(crate) fn cycle_recorded(
    root: &Path,
    st: RunnerState,
    runner_project: Option<&Path>,
) -> Result<(), String> {
    let udid = st.udid.clone();
    let bundle = st.bundle.clone();
    let cycle_port = st.port;
    // Carry the supervise flag across the cycle so the
    // sidecar re-attaches to the new xcodebuild after `up` returns.
    // Otherwise `runner cycle` from inside a supervisor-managed runner
    // would silently drop supervision.
    let had_supervisor = st.supervisor_pid.is_some();
    println!("cycling runner: udid={udid} port={cycle_port} bundle={bundle:?}");

    // Try the in-process soft-cycle first: if the XCUITest host is alive
    // and answering /health, it can bounce its server + relaunch the app
    // in seconds without the ~36 s SIGINT-teardown + xcodebuild respawn.
    // Anything else (host dead, wedged, or an older runner that never
    // learned /soft-cycle) falls back to the byte-identical hard cycle,
    // preserving the N=1 / no-supervisor contract.
    match smix_runner_client::soft_cycle_plan(try_soft_cycle(cycle_port)) {
        smix_runner_client::CyclePlan::Soft { wall_ms } => {
            println!(
                "runner soft-cycled: recovered in {wall_ms}ms on port {cycle_port} \
                 (host survived, no xcodebuild respawn)"
            );
            Ok(())
        }
        smix_runner_client::CyclePlan::HardFallback { reason } => {
            println!("soft-cycle unavailable ({reason}); hard-cycling via xcodebuild");
            // No: a cycle restarts the runner the ledger names. If
            // something else holds the port, the restart is not what is
            // wanted anyway — better to say so than to clear the way by
            // ending somebody else's session. A live holder is not
            // asked about: the cycle brings the same runner back on the
            // same device and port for whoever is driving it — the
            // supervisor does this in the middle of somebody's run.
            down_with(cycle_port, false, true)?;
            up(
                root,
                &udid,
                cycle_port,
                bundle.as_deref(),
                runner_project,
                UpOptions {
                    supervise: had_supervisor,
                    ..Default::default()
                },
            )
        }
    }
}
