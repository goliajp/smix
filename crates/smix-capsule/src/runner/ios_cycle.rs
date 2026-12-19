use super::*;

/// `smix runner cycle`.
///
/// Reads what the device ledgers record on `port` and restarts that runner
/// on the same device, port and bundle. A runner that answers restarts in
/// place: its process and its supervisor stay. Otherwise it is torn down
/// (SIGINT + wait) and brought up again, with a new supervisor when one was
/// recorded. The per-udid derived-data directory
/// (`.smix/runner/derived-data-<udid>/`) is kept by both [`down`] and
/// [`up`], so the second `xcodebuild test-without-building` boots in ~3 s
/// instead of the ~15 s cold path.
///
/// When the XCTest test-host observes `** TEST INTERRUPTED **`, the
/// safest recovery is to cycle. This verb exposes cycle explicitly, and
/// is also invoked internally by the runner supervisor.
///
/// Errors if no device's ledger records a runner on `port`; use
/// `smix runner up` for a cold start.
pub fn cycle(root: &Path, port: u16, runner_project: Option<&Path>) -> Result<(), CycleError> {
    cycle_with(
        &mut RealBringUp,
        &machine_leases().map_err(CycleError::NoLedgers)?,
        root,
        port,
        runner_project,
    )
}

/// [`cycle`] for the runner `udid`'s own ledger records, whatever else is
/// recorded on its port.
pub fn cycle_device(
    root: &Path,
    udid: &str,
    runner_project: Option<&Path>,
) -> Result<(), CycleError> {
    let leases = machine_leases().map_err(CycleError::NoLedgers)?;
    let st = crate::runner_state::find(&leases, crate::runner_state::Lookup::Device(udid))
        .map_err(CycleError::RunnerUnread)?
        .ok_or_else(|| CycleError::DeviceNotRecorded(udid.to_string()))?;
    cycle_recorded(
        &mut RealBringUp,
        &leases,
        root,
        st,
        runner_project,
        None,
        AskedBy::Command,
    )
    .map(|_| ())
}

/// [`cycle`], with the bring-up attempts performed by `attempter`, so a
/// hard cycle on a phone can be watched without one.
pub fn cycle_with(
    attempter: &mut dyn BringUpAttempter,
    leases: &smix_lease::store::LeaseDir,
    root: &Path,
    port: u16,
    runner_project: Option<&Path>,
) -> Result<(), CycleError> {
    let st = recorded_on(leases, port)?.state;
    cycle_recorded(
        attempter,
        leases,
        root,
        st,
        runner_project,
        None,
        AskedBy::Command,
    )
    .map(|_| ())
}

pub(crate) fn recorded_on(
    leases: &smix_lease::store::LeaseDir,
    port: u16,
) -> Result<crate::runner_state::RecordedRunner, CycleError> {
    crate::runner_state::find_recorded(leases, crate::runner_state::Lookup::Port(port))
        .map_err(|e| CycleError::RunnerUnread(e.to_string()))?
        .ok_or(CycleError::NotRecorded(port))
}

/// Who asked for a cycle, which says who watches the runner after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskedBy {
    /// A command that ends: a sidecar that was recorded is started again.
    Command,
    /// The supervisor itself, which goes on watching: no sidecar is started.
    Supervisor,
}

/// What a cycle did to the runner's process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cycled {
    /// The process went on and restarted its server.
    InPlace,
    /// It was stopped and another one started.
    Restarted,
}

/// Cycle the runner a ledger row names — the one `up` already found, so
/// the recovery acts on the record the decision was made about rather
/// than reading a book a second time. `said` is the build the calling
/// command would start, when it is one that builds.
pub(crate) fn cycle_recorded(
    attempter: &mut dyn BringUpAttempter,
    leases: &smix_lease::store::LeaseDir,
    root: &Path,
    st: RunnerState,
    runner_project: Option<&Path>,
    said: Option<RunnerTarget<'_>>,
    asked_by: AskedBy,
) -> Result<Cycled, CycleError> {
    let udid = st.udid.clone();
    let bundle = st.bundle.clone();
    let cycle_port = st.port;
    // the teardown ends the recorded sidecar, so a command's cycle starts
    // one again; without it `runner cycle` would silently drop supervision
    let sidecar = st.supervisor_pid.is_some() && asked_by == AskedBy::Command;
    // before anything is sent: the soft cycle restarts whatever answers on
    // the port, and the hard one could not bring the runner back there
    let on = crate::runner_rows::live_on_port_except(leases, cycle_port, &udid);
    if let Some(beside) = on.first() {
        return Err(CycleError::PortShared {
            port: cycle_port,
            message: beside.cycle_refusal(leases, cycle_port, &udid),
        });
    }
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
            Ok(Cycled::InPlace)
        }
        smix_runner_client::CyclePlan::HardFallback { reason } => {
            println!("soft-cycle unavailable ({reason}); hard-cycling via xcodebuild");
            // read before the teardown, which drops the rows that say it
            let (build, note) = rebuild_for(leases, &udid, said).map_err(CycleError::Rebuild)?;
            if let Some(note) = note {
                println!("runner cycle: {note}");
            }
            // No: a cycle restarts the runner the ledger names. If
            // something else holds the port, the restart is not what is
            // wanted anyway — better to say so than to clear the way by
            // ending somebody else's session. A live holder is not
            // asked about: the cycle brings the same runner back on the
            // same device and port for whoever is driving it — the
            // supervisor does this in the middle of somebody's run.
            down_with(Named::Device(&udid), false, true).map_err(CycleError::Down)?;
            up_admitted(
                attempter,
                leases,
                root,
                &udid,
                cycle_port,
                bundle.as_deref(),
                runner_project,
                UpOptions {
                    supervise: sidecar,
                    ..Default::default()
                },
                build.target(),
            )
            .map(|()| Cycled::Restarted)
            .map_err(|up| CycleError::Left {
                error: Box::new(CycleError::Up(up)),
                left: crate::left::Left::PreviousRunnerStopped {
                    udid: udid.clone(),
                    port: cycle_port,
                },
            })
        }
    }
}
