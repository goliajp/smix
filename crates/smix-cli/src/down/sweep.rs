use super::*;

use smix_capsule::shutdown_gate::{StoppedByMe, unrecorded_holder_gate};
use smix_lease::{Lease, Resource, store};
use smix_simctl::registry::{DeviceKind, RegisteredSim};

const BOOTED_BY_SMIX: Resource = Resource::Booted { by_us: true };

pub(super) fn sweep_recorders(
    reg: &Option<SimRegistry>,
    books: &Books,
    leases: &store::LeaseDir,
    problems: &mut Vec<String>,
    skip: &Skip,
) {
    println!("=== 4. orphan recorders / motion loops (registered UDIDs only) ===");
    let Some(reg) = reg else { return };
    for (alias, sim) in reg.sims() {
        if let Some(why) = skip.why(&sim.udid) {
            println!("  {alias} ({}): {why}", sim.udid);
            continue;
        }
        let Some(expected) = recorded_boot(books, &sim.udid) else {
            continue;
        };
        let mut authorize = || may_use_boot(leases, alias, &sim.udid, expected, problems);
        sweep_device_recorders(sim, &mut authorize, pkill);
    }
}

fn sweep_device_recorders(
    sim: &RegisteredSim,
    authorize: &mut impl FnMut() -> bool,
    signal: impl Fn(&str, &str, &str) -> bool,
) {
    // scope the patterns to the registered device; other projects use the same tools
    if authorize() {
        signal(
            "-INT",
            &format!("simctl io.*{}.*recordVideo", sim.udid),
            &format!("recordVideo ({})", sim.device_name),
        );
    } else {
        return;
    }
    if authorize() {
        signal(
            "-TERM",
            &format!("simctl launch.*{}.*com.apple.Preferences", sim.udid),
            &format!("motion loop ({})", sim.device_name),
        );
    }
}

fn recorded_boot<'a>(books: &'a Books, id: &str) -> Option<&'a Lease> {
    let Ok(facts) = books.get(id)? else {
        return None;
    };
    let lease = &facts.existing.as_ref()?.lease;
    (lease.device_id.eq_ignore_ascii_case(id) && smix_lease::may_shut_down(Some(lease)))
        .then_some(lease)
}

fn boot_refusal(
    leases: &store::LeaseDir,
    id: &str,
    expected: &Lease,
    refusal: impl FnOnce(&str) -> Option<String>,
) -> Result<Option<String>, String> {
    if let Some(why) = refusal(id) {
        return Ok(Some(why));
    }
    let facts = store::collect_facts(leases, id).map_err(|e| unreadable_refusal(leases, id, &e))?;
    match teardown_verdict(Ok(&facts)) {
        Teardown::NotOurs => Ok(Some("there is no longer a boot row owned by smix".into())),
        Teardown::OursButHeld { pid } => Ok(Some(format!("held by live pid {pid}"))),
        Teardown::Unreadable(why) => Err(why),
        Teardown::Proceed => {
            let changed = facts
                .existing
                .is_some_and(|current| !same_lease(&current.lease, expected));
            Ok(changed.then(|| "the lease changed after enumeration".into()))
        }
    }
}

fn may_use_boot(
    leases: &store::LeaseDir,
    alias: &str,
    id: &str,
    expected: &Lease,
    problems: &mut Vec<String>,
) -> bool {
    match boot_refusal(leases, id, expected, scope_refusal) {
        Ok(None) => true,
        Ok(Some(why)) => {
            println!("  {alias} ({id}): left alone — {why}");
            false
        }
        Err(why) => {
            report_problem(problems, why);
            false
        }
    }
}

/// What a sweep left behind it, by device.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Left {
    /// Ledgers a second sweep would still settle.
    pub(crate) open: Vec<String>,
    /// Ledgers on devices held by another live process or a scope.
    pub(crate) held: Vec<String>,
}

/// Step 1's question, asked after the sweep.
pub(crate) fn left_open() -> Result<Left, String> {
    let leases = smix_capsule::runner::machine_leases()?;
    Ok(left(&read_books(&leases, Vec::new())?, scope_refusal))
}

fn left(books: &Books, refusal: impl Fn(&str) -> Option<String>) -> Left {
    let mut left = Left::default();
    for (id, facts) in books {
        if !matches!(facts, Ok(f) if f.existing.is_none()) && refusal(id).is_some() {
            left.held.push(id.clone());
            continue;
        }
        match facts {
            Err(_) => left.open.push(id.clone()),
            Ok(facts) => match &facts.existing {
                None => {}
                Some(held) if held_by_another(held).is_some() => left.held.push(id.clone()),
                Some(_) => left.open.push(id.clone()),
            },
        }
    }
    left
}

pub(super) async fn shutdown_registered(
    reg: &Option<SimRegistry>,
    books: &Books,
    leases: &store::LeaseDir,
    problems: &mut Vec<String>,
    smix_dir: &Path,
    skip: &Skip,
) -> Result<(), crate::CliError> {
    println!("=== 5. shutdown registered sims (per-UDID) ===");
    let Some(reg) = reg else {
        println!(
            "  no registry at {} — skipping sim shutdown",
            smix_dir.display()
        );
        return Ok(());
    };
    let simctl = SimctlClient::new();
    let devices = simctl
        .list_devices()
        .await
        .map_err(|e| crate::CliError::tool_said(&e, e.to_string()))?;
    let adb = smix_adb::AdbClient::new();
    let running_emulators =
        crate::teardown_gate::running_emulators(adb.devices().await.map_err(|e| e.to_string()));
    for (alias, sim) in reg.sims() {
        let Some(expected) = recorded_boot(books, &sim.udid) else {
            continue;
        };
        if let Some(why) = skip.why(&sim.udid) {
            println!("  {alias} ({}): {why}", sim.udid);
            continue;
        }
        let booted = match sim.kind {
            DeviceKind::Emulator => running_emulators
                .as_ref()
                .map(|up| up.contains(&sim.udid))
                .map_err(String::as_str),
            _ => Ok(devices
                .iter()
                .any(|d| d.udid.eq_ignore_ascii_case(&sim.udid) && d.state == "Booted")),
        };
        match booted {
            Ok(true) => {}
            // the ledgers' step has tried to end one adb does not list
            Ok(false) if sim.kind == DeviceKind::Emulator => {
                problems.extend(still_runs(alias, &sim.udid));
                continue;
            }
            Ok(false) => continue,
            Err(why) => {
                if may_use_boot(leases, alias, &sim.udid, expected, problems) {
                    problems.push(format!(
                        "{alias} ({}) left alone: adb could not say whether it is running: {why}",
                        sim.udid
                    ));
                }
                continue;
            }
        }
        let gate = |device: &str| unrecorded_holder_gate(device, &StoppedByMe::default());
        let boot_ok = may_use_boot(leases, alias, &sim.udid, expected, problems);
        // a runner the runner step stopped has stopped answering on its port,
        // so none of it is left to be taken for a holder
        if super::held::shutdown_permitted(boot_ok, alias, &sim.udid, skip, &gate, problems) {
            stop_device(&simctl, alias, sim).await?;
            finish_shutdown(leases, alias, &sim.udid, expected, problems);
        }
    }
    Ok(())
}

/// What is said of an emulator adb does not call ready and that is not
/// seen to be off.
fn still_runs(alias: &str, serial: &str) -> Option<String> {
    match smix_adb::process_on(serial) {
        Ok(None) => None,
        Ok(Some(process)) => Some(format!(
            "{alias} ({serial}) is not off: its emulator process runs (pid {}) and adb does not \
             call it ready",
            process.pid
        )),
        Err(why) => Some(format!(
            "whether {alias} ({serial}) is off was not read: {why}"
        )),
    }
}

async fn stop_device(
    simctl: &SimctlClient,
    alias: &str,
    sim: &RegisteredSim,
) -> Result<(), crate::CliError> {
    if sim.kind == DeviceKind::Emulator {
        crate::sim_shutdown::stop_emulator(&sim.udid)
            .await
            .map_err(|e| {
                crate::CliError::said_of(&e, format!("shutdown {alias} ({}): {e}", sim.udid))
            })
    } else {
        simctl.shutdown(&sim.udid).await.map_err(|e| {
            crate::CliError::tool_said(&e, format!("shutdown {alias} ({}): {e}", sim.udid))
        })
    }
}

fn finish_shutdown(
    leases: &store::LeaseDir,
    alias: &str,
    id: &str,
    expected: &Lease,
    problems: &mut Vec<String>,
) {
    println!("  shutdown {alias} ({id})");
    if !may_use_boot(leases, alias, id, expected, problems) {
        return;
    }
    if let Err(e) = store::retain_resources(leases, id, |row| row != &BOOTED_BY_SMIX) {
        eprintln!("  {id}: boot row not cleared: {e}");
    }
    if may_act(leases, id, problems) {
        if let Some(why) = changed_holder(leases, id, expected) {
            report_problem(problems, why);
        } else {
            crate::sim_shutdown::end_the_keeper(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_signals_require_a_fresh_boot_row_and_scope() {
        let dir = tempfile::tempdir().expect("disposable ledger directory");
        let leases = store::LeaseDir::at(dir.path().join("leases"));
        let sim = RegisteredSim {
            udid: "RECORDER-DEVICE".into(),
            device_name: "recorder device".into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
            kind: DeviceKind::Simulator,
            destructive_opt_in: Default::default(),
        };
        store::add_resource(&leases, &sim.udid, BOOTED_BY_SMIX).expect("record a boot");
        let books = read_books(&leases, [sim.udid.clone()]).expect("enumerate");
        let old = recorded_boot(&books, &sim.udid).expect("initial boot row");
        let signals = std::cell::RefCell::new(Vec::new());
        let send = |signal: &str, pattern: &str, _: &str| {
            signals
                .borrow_mut()
                .push((signal.to_string(), pattern.to_string()));
            store::drop_resource_kind(&leases, &sim.udid, &BOOTED_BY_SMIX)
                .expect("another teardown removes the boot row between signals");
            true
        };
        let active_scope = std::cell::Cell::new(true);
        let mut authorize = || {
            boot_refusal(&leases, &sim.udid, old, |_| {
                active_scope
                    .get()
                    .then(|| "scope acquired after enumeration".into())
            })
            .expect("ledger reads")
            .is_none()
        };
        sweep_device_recorders(&sim, &mut authorize, send);
        assert!(
            signals.borrow().is_empty(),
            "the new scope refuses the first signal"
        );
        active_scope.set(false);
        sweep_device_recorders(&sim, &mut authorize, send);
        assert_eq!(
            signals.into_inner(),
            [(
                "-INT".into(),
                format!("simctl io.*{}.*recordVideo", sim.udid)
            )]
        );
        assert!(
            boot_refusal(&leases, &sim.udid, old, |_| None)
                .is_ok_and(|why| why.is_some_and(|why| why.contains("no longer a boot row")))
        );
    }

    /// One ledger held by a live process that is not this one, one whose
    /// holder has ended, one this process holds, and a device with none.
    #[test]
    fn a_ledger_another_live_process_holds_is_left_and_named_apart() {
        use smix_lease::store::{LeaseDir, add_resource, set_holder};
        let dir = tempfile::tempdir().expect("tempdir");
        let leases = LeaseDir::at(dir.path().join("leases"));
        let booted = || smix_lease::Resource::Booted { by_us: true };
        for id in ["DEVICE-HELD", "DEVICE-ENDED", "DEVICE-MINE"] {
            add_resource(&leases, id, booted()).expect("write a ledger");
        }
        let mut stranger = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("spawn sleep");
        // between fork and exec the child's command line is still this test's
        let started = std::time::Instant::now();
        let alive = loop {
            let id = smix_lease::holder::identify_checked(stranger.id())
                .expect("the table answers")
                .expect("identify the stranger");
            if id.cmd.contains("sleep") || started.elapsed().as_secs() > 5 {
                break id;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        set_holder(&leases, "DEVICE-HELD", alive).expect("name the holder");
        let mut gone = std::process::Command::new("true")
            .spawn()
            .expect("spawn true");
        let ended = smix_lease::ProcIdentity {
            pid: gone.id(),
            started_at: "Thu Jan  1 00:00:00 1970".into(),
            cmd: "smix run left.yaml".into(),
        };
        gone.wait().expect("reap");
        set_holder(&leases, "DEVICE-ENDED", ended).expect("name the holder");

        let books = read_books(&leases, vec!["DEVICE-NONE".to_string()]).expect("read the books");
        let read = left(&books, |_| None);
        stranger.kill().expect("end the stranger this test started");
        stranger.wait().expect("reap");
        assert_eq!(books.len(), 4, "ledgers and devices read");
        assert_eq!(
            read,
            Left {
                open: vec!["DEVICE-ENDED".into(), "DEVICE-MINE".into()],
                held: vec!["DEVICE-HELD".into()],
            }
        );
    }
}
