//! Holding a device for the length of a command, so another run does not take it.

use crate::CliError;

/// Take the device's lease for one destructive command, run it, give it back.
///
/// The two commands that reach this — `sim uninstall` and
/// `sim keychain-reset` — take data away, and until now either would run
/// happily against a device somebody else's session was driving. The gate
/// is the same one the SDK uses; what is new is that the CLI goes through
/// it rather than around it via `SimctlClient`'s inherent methods.
///
/// Any settling of a previous holder's abandoned session is printed
/// rather than swallowed: a command that quietly tore down someone's
/// leftovers and then did its own destructive work would leave the person
/// unable to tell the two apart afterwards.
pub(crate) async fn with_device_lease<'a, F, Fut, T>(
    // Whatever drives the device, not one platform's driver.
    // `Leased::acquire` has always taken `&dyn DeviceControl`; this
    // named a concrete iOS type only because iOS was the only caller,
    // and that is what would have made the Android arm build a second
    // way of taking a lease rather than use this one.
    control: &'a dyn smix_sdk::device_control::DeviceControl,
    udid: &str,
    body: F,
) -> Result<T, CliError>
where
    F: FnOnce(smix_sdk::leased::Leased<'a>) -> Fut,
    Fut: std::future::Future<Output = Result<(T, smix_sdk::leased::Leased<'a>), CliError>>,
{
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::host)?;
    let leased = smix_sdk::leased::Leased::acquire(
        control,
        &leases,
        udid,
        &smix_capsule::reconcile::Reconciler,
    )?;
    for report in leased.settled() {
        println!("settled first: {}", report.line);
    }
    let (out, leased) = body(leased).await?;
    leased
        .release()
        .map_err(|e| CliError::host(e.to_string()))?;
    Ok(out)
}

/// Holds a device lease for as long as a `smix run` is in progress.
///
/// A run is the longest thing the CLI does to a device, and until now it
/// announced nothing: `smix sim uninstall` aimed at the same device would
/// proceed happily alongside it, and whichever landed second won.
///
/// Released on drop. Drop cannot report a failure, so a failed release is
/// printed rather than returned — and it is not serious: an unreleased
/// lease is found by the next command, which sees the holder is gone and
/// settles it. Releasing just makes the device free sooner.
pub(crate) struct RunLease {
    pub(crate) leases: smix_lease::store::LeaseDir,
    pub(crate) device_id: String,
    pub(crate) inherited: Vec<smix_lease::Resource>,
}

impl Drop for RunLease {
    fn drop(&mut self) {
        // Keep what was inherited: an adopted runner and its forwarder
        // belong to the ledger after this run as much as before it.
        if let Err(e) = smix_lease::store::drop_process_rows_except(
            &self.leases,
            &self.device_id,
            &self.inherited,
        ) {
            eprintln!(
                "warning: device lease not released for {}: {e}",
                self.device_id
            );
        }
    }
}

/// Take the device for this run, settling an abandoned session first.
///
/// `None` device means the platform picks one later, and a lease cannot
/// be taken on a device nobody has named yet — the run proceeds
/// unannounced, exactly as it did before leases existed.
pub(crate) fn hold_run_lease(udid: Option<&str>) -> Result<Option<RunLease>, CliError> {
    let Some(udid) = udid else {
        return Ok(None);
    };
    // A run outside a workspace still gets a lease: the ledger is the
    // machine's.
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return Ok(None);
    };
    let control = smix_sdk::ios_device::IosDeviceControl::new();
    let leased = smix_sdk::leased::Leased::acquire(
        &control,
        &leases,
        udid,
        &smix_capsule::reconcile::Reconciler,
    )?;
    for report in leased.settled() {
        println!("settled first: {}", report.line);
    }
    let inherited = leased.inherited().to_vec();
    Ok(Some(RunLease {
        leases,
        device_id: udid.to_string(),
        inherited,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::store::{self, LeaseDir};
    use smix_lease::{CleanupAction, CleanupExecutor, CleanupReport, ProcIdentity, Resource};

    struct NothingToClose;

    impl CleanupExecutor for NothingToClose {
        fn execute(&self, _: &str, actions: &[CleanupAction]) -> Vec<CleanupReport> {
            panic!("asked to close {actions:?}");
        }
    }

    fn gone(cmd: &str) -> ProcIdentity {
        ProcIdentity {
            pid: 1,
            started_at: "Thu Jan  1 00:00:01 1970".into(),
            cmd: cmd.into(),
        }
    }

    fn runner(proc: ProcIdentity) -> Resource {
        Resource::Runner {
            port: 22097,
            proc,
            bundle: None,
            log: None,
        }
    }

    fn take(leases: &LeaseDir) -> RunLease {
        let control = smix_sdk::ios_device::IosDeviceControl::new();
        let leased =
            smix_sdk::leased::Leased::acquire(&control, leases, "UDID-RUN", &NothingToClose)
                .expect("the device is granted");
        RunLease {
            leases: leases.clone(),
            device_id: "UDID-RUN".into(),
            inherited: leased.inherited().to_vec(),
        }
    }

    // red when the end of a run keeps only the very rows it inherited
    #[test]
    fn a_runner_restarted_during_a_run_is_there_for_the_next_one() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let sidecar = Resource::Supervisor {
            proc: store::identify_self(),
        };
        let restarted = runner(
            smix_lease::holder::identify_checked(1)
                .expect("the process table answers")
                .expect("pid 1 is always there"),
        );
        store::record_boot(&leases, "UDID-RUN", true).expect("smix booted it");
        for row in [runner(store::identify_self()), sidecar.clone()] {
            store::add_resource(&leases, "UDID-RUN", row).expect("what was up before the run");
        }
        store::set_holder(&leases, "UDID-RUN", gone("smix runner up")).expect("its holder");

        let run = take(&leases);
        assert_eq!(run.inherited.len(), 2);
        store::add_resource(&leases, "UDID-RUN", restarted.clone()).expect("the new runner");
        drop(run);

        let lease = store::read(&leases, "UDID-RUN")
            .expect("read")
            .expect("kept");
        let rows = [Resource::Booted { by_us: true }, sidecar, restarted];
        assert!(lease.known_resources().eq(&rows), "{:?}", lease.resources);

        // the run is this process; the next one finds it ended
        store::set_holder(&leases, "UDID-RUN", gone("smix run")).expect("the run ended");
        let next = take(&leases);
        assert_eq!(next.inherited, rows[1..]);
    }

    #[test]
    fn a_runner_a_run_brought_up_itself_goes_with_it() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        store::record_boot(&leases, "UDID-RUN", true).expect("smix booted it");
        let run = take(&leases);
        store::add_resource(&leases, "UDID-RUN", runner(store::identify_self())).expect("its own");
        drop(run);
        let lease = store::read(&leases, "UDID-RUN")
            .expect("read")
            .expect("kept");
        assert!(
            lease
                .known_resources()
                .eq(&[Resource::Booted { by_us: true }]),
            "{:?}",
            lease.resources
        );
    }

    // red when the end of a run leaves the row of a runner that ended in it
    #[test]
    fn a_runner_that_ended_during_a_run_is_not_the_next_ones_to_clean_up() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let mut child = std::process::Command::new("sleep")
            .arg("600")
            .spawn()
            .expect("a stand-in for the runner");
        let up = smix_lease::holder::identify_checked(child.id())
            .expect("the process table answers")
            .expect("it was just started");
        store::record_boot(&leases, "UDID-RUN", true).expect("smix booted it");
        store::add_resource(&leases, "UDID-RUN", runner(up)).expect("up before the run");
        store::set_holder(&leases, "UDID-RUN", gone("smix runner up")).expect("its holder");

        let run = take(&leases);
        assert_eq!(run.inherited.len(), 1);
        child.kill().expect("end this test's own child");
        child.wait().expect("reap it");
        drop(run);

        let lease = store::read(&leases, "UDID-RUN")
            .expect("read")
            .expect("kept");
        let booted = [Resource::Booted { by_us: true }];
        assert!(lease.known_resources().eq(&booted), "{:?}", lease.resources);
        store::set_holder(&leases, "UDID-RUN", gone("smix run")).expect("the run ended");
        assert!(take(&leases).inherited.is_empty());
    }
}
