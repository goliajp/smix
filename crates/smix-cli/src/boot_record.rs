//! Registry locale enforcement and emulator ledger updates.

use crate::BootClaim;
use smix_capsule::emulator_process::{NotOurs, may_be_the_recorded};

/// Registry-driven locale enforcement. When the device's registry entry
/// has a `locale`, make the simulator's first AppleLanguages entry match;
/// if it does not, write the preference and reboot once. This covers a
/// simulator that defaulted to a language other than the one the app was
/// built for.
pub(crate) async fn enforce_registered_locale(
    simctl: &smix_simctl::SimctlClient,
    device: &str,
    udid: &str,
) -> Result<(), crate::CliError> {
    if let Some(spec) = crate::lookup_registered(device)
        && let Some(desired) = spec.locale.as_ref()
    {
        let current = simctl.current_locale(udid).await.map_err(|e| {
            let said = format!("{device}: its locale could not be read: {e}");
            crate::CliError::tool_said(&e, said)
        })?;
        if current.as_deref() == Some(desired.as_str()) {
            println!("locale: {desired} ok");
        } else {
            eprintln!(
                "locale: enforcing {desired} (current {})",
                current.as_deref().unwrap_or("<unset>")
            );
            simctl
                .set_locale(udid, desired, Some(&desired.replace('-', "_")))
                .await?;
            // Defaults apply at process start — must reboot.
            simctl.shutdown(udid).await?;
            simctl
                .boot_and_wait(udid, std::time::Duration::from_secs(60))
                .await?;
            println!("locale: {desired} enforced + sim re-booted");
        }
    }
    Ok(())
}

/// Record that smix booted (or found running) this emulator, with which
/// AVD it is when that is known. A write that fails is said, not fatal:
/// the device is up either way.
pub(crate) fn record_emulator_boot(
    udid: &str,
    claim: BootClaim,
    identity: Option<smix_lease::Resource>,
) {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return;
    };
    for said in record_in(&leases, udid, claim, identity) {
        eprintln!("warning: {said}");
    }
}

/// [`record_emulator_boot`] in the ledgers of `leases`; what to warn of.
fn record_in(
    leases: &smix_lease::store::LeaseDir,
    udid: &str,
    claim: BootClaim,
    identity: Option<smix_lease::Resource>,
) -> Vec<String> {
    let ours = claim == BootClaim::ClaimAsOurs;
    let (identity, said) = if ours {
        // it was off, so what the ledger names there is over
        the_recorded_one_quit(leases, udid, identity)
    } else {
        of_the_one_there(leases, udid, identity)
    };
    let mut warnings: Vec<String> = said.into_iter().collect();
    if let Err(e) = smix_lease::store::record_boot(leases, udid, ours) {
        warnings.push(format!("boot not recorded in the device ledger: {e}"));
    }
    if let Some(row) = identity
        && let Err(e) = smix_lease::store::add_resource(leases, udid, row)
    {
        warnings.push(format!(
            "which AVD {udid} is was not recorded in the device ledger: {e}"
        ));
    }
    warnings
}

/// An emulator was found running on `udid`, `found` when the ledger does not
/// name its AVD yet. When the one smix recorded there has quit, its boot and
/// its row say nothing of this one and go. The row to write, and what to warn
/// of.
fn of_the_one_there(
    leases: &smix_lease::store::LeaseDir,
    udid: &str,
    found: Option<smix_lease::Resource>,
) -> (Option<smix_lease::Resource>, Option<String>) {
    let judged = may_be_the_recorded(udid, leases);
    of_the_one_judged(leases, udid, found, judged)
}

fn of_the_one_judged(
    leases: &smix_lease::store::LeaseDir,
    udid: &str,
    found: Option<smix_lease::Resource>,
    judged: Result<(), NotOurs>,
) -> (Option<smix_lease::Resource>, Option<String>) {
    use smix_lease::Resource;
    let named = |r: &Resource| match r {
        Resource::Emulator { avd, .. } => Some(avd.clone()),
        _ => None,
    };
    let of_another_avd = || {
        let there = found.as_ref().and_then(named)?;
        let lease = smix_lease::store::read(leases, udid).ok().flatten()?;
        let recorded = lease.known_resources().find_map(named)?;
        (recorded != there).then_some(())
    };
    match judged {
        Ok(()) => (found, None),
        // an AVD of another name is another emulator, whatever the table says
        Err(NotOurs::Unread(_)) if of_another_avd().is_some() => {
            the_recorded_one_quit(leases, udid, found)
        }
        Err(NotOurs::Unread(why)) => {
            // the recorded process stays, which tells the two apart later
            let said = format!(
                "whether the boot recorded on {udid} is of the emulator there was not read: {why}"
            );
            (None, Some(said))
        }
        Err(NotOurs::Another(_)) => {
            let found = found.or_else(|| {
                let there = smix_adb::process_on(udid).ok().flatten()?;
                Some(Resource::Emulator {
                    avd: there.avd,
                    console_log: None,
                    proc: None,
                })
            });
            the_recorded_one_quit(leases, udid, found)
        }
    }
}

/// Drop what was of the boot of an emulator that quit, for the row of `there`,
/// the one on its port now. Settings a run changed go with it when the AVD is
/// another, and stay when it was started again. When which AVD is there is not
/// known, the row of the one that quit stays beside them, to tell later.
fn the_recorded_one_quit(
    leases: &smix_lease::store::LeaseDir,
    udid: &str,
    there: Option<smix_lease::Resource>,
) -> (Option<smix_lease::Resource>, Option<String>) {
    use smix_lease::Resource;
    let lease = smix_lease::store::read(leases, udid).ok().flatten();
    let rows = || lease.iter().flat_map(smix_lease::Lease::known_resources);
    let changes = rows().find_map(|r| match r {
        Resource::Environment { changes } => Some(changes),
        _ => None,
    });
    let avd = |r: &Resource| match r {
        Resource::Emulator { avd, .. } => Some(avd.clone()),
        _ => None,
    };
    let another = rows()
        .find_map(avd)
        .zip(there.as_ref().and_then(avd))
        .filter(|(quit, there)| quit != there);
    let kept = |r: &Resource| match r {
        Resource::Environment { .. } => another.is_none(),
        Resource::Emulator { .. } => there.is_none() && changes.is_some(),
        r => !smix_lease::ends_with_the_boot(r),
    };
    if let Err(e) = smix_lease::store::retain_resources(leases, udid, kept) {
        let said = format!("the boot recorded on {udid} is of an emulator that quit: {e}");
        return (None, Some(said));
    }
    let said = another.zip(changes).map(|((quit, there), changes)| {
        let said = smix_target::environment::not_put_on(&quit, &there, changes);
        format!("{udid}: {said}")
    });
    (there, said)
}

/// Take back a boot record written before a start that never came up.
pub(crate) fn withdraw_emulator_boot(udid: &str) {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        return;
    };
    if let Err(e) = smix_lease::store::drop_resource_kind(
        &leases,
        udid,
        &smix_lease::Resource::Booted { by_us: true },
    ) {
        eprintln!("warning: the boot record for {udid} was not withdrawn: {e}");
    }
}

/// The row for the emulator `udid` found running, from the AVD its console
/// names, and why that name was not read when it was not. A boot found
/// running is recorded without the AVD then, and that is said on stderr.
pub(crate) async fn found_running_named(
    udid: &str,
) -> (Option<smix_lease::Resource>, Option<String>) {
    let unread = match smix_adb::AdbClient::new().avd_name(udid).await {
        Ok(avd) if !avd.is_empty() => return (found_running(udid, avd), None),
        Ok(_) => "its console named no AVD".to_string(),
        Err(e) => e.to_string(),
    };
    eprintln!(
        "warning: which AVD {udid} runs was not read ({unread}), so the device ledger \
         records this boot without the AVD's name and cannot tell it from another AVD \
         started later on {udid}'s port"
    );
    (None, Some(unread))
}

/// The row for an emulator found running as `avd`; `None` when the ledger
/// already names that AVD, whose row may say which process smix started
/// and where its console goes.
pub(crate) fn found_running(udid: &str, avd: String) -> Option<smix_lease::Resource> {
    let named = match smix_capsule::runner::machine_leases() {
        Ok(leases) => match smix_lease::store::read(&leases, udid) {
            Ok(lease) => lease.is_some_and(|lease| {
                lease.known_resources().any(
                    |r| matches!(r, smix_lease::Resource::Emulator { avd: of, .. } if *of == avd),
                )
            }),
            // an unreadable ledger is not written into below either
            Err(_) => false,
        },
        Err(_) => false,
    };
    (!named).then_some(smix_lease::Resource::Emulator {
        avd,
        console_log: None,
        proc: None,
    })
}

/// Write down which process the emulator smix just started is: the one
/// whose command line names the AVD and the port, with its start time.
/// Only a process recorded here may later be ended by its pid. `None` when
/// it was recorded; otherwise the sentence saying which device's process
/// was not recorded and why, for the boot's result.
pub(crate) fn record_emulator_process(
    udid: &str,
    avd: &str,
    console: &std::path::Path,
) -> Option<String> {
    let recorded = identity_of(&smix_adb::emulator_processes(), avd, udid).and_then(|started| {
        let leases = smix_capsule::runner::machine_leases()?;
        let row = smix_lease::Resource::Emulator {
            avd: avd.to_string(),
            console_log: Some(console.display().to_string()),
            proc: Some(started),
        };
        smix_lease::store::add_resource(&leases, udid, row).map_err(|e| e.to_string())
    });
    recorded.err().map(|why| not_recorded(udid, &why))
}

/// The sentence for a process that was not recorded. A ledger error can
/// end in its own full stop (a malformed ledger's does), which is not
/// doubled.
fn not_recorded(udid: &str, why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!(
        "which process {udid} is was not recorded in the device ledger: {why}. \
         smix will not end that process by its pid"
    )
}

/// The identity of the emulator `running` lists for this AVD and serial,
/// read from the process table, when the command line read with it names
/// the same emulator: a pid listed a moment ago may be a child still under
/// its parent's command line, or a pid since taken by another process.
/// Otherwise why it is not that emulator's.
fn identity_of(
    running: &[smix_adb::EmulatorProcess],
    avd: &str,
    udid: &str,
) -> Result<smix_lease::ProcIdentity, String> {
    let of = format!("the emulator of {avd} on {udid}'s port");
    let pid = started_for(running, avd, udid)
        .ok_or_else(|| format!("no process in the process table is {of}"))?;
    // the arguments first: read after the identity, they could be those of a
    // program the process ran since, over the identity of the one before
    let (args, read) = match smix_lease::procinfo::args(pid)
        .and_then(|args| Ok(args.zip(smix_lease::holder::identify_checked(pid)?)))
    {
        Ok(Some(both)) => both,
        Ok(None) => {
            return Err(format!(
                "process {pid}, listed as {of}, had ended when read again"
            ));
        }
        Err(e) => {
            return Err(format!(
                "process {pid}, listed as {of}, could not be read again: {e}"
            ));
        }
    };
    smix_adb::emulator_process(pid, &args)
        .and_then(|again| started_for(&[again], avd, udid))
        .map(|_| read.clone())
        .ok_or_else(|| {
            format!(
                "process {pid}, listed as {of}, read again runs `{}`, which is not that emulator",
                read.cmd
            )
        })
}

/// The emulator process whose command line names exactly this AVD and the
/// port of this serial.
fn started_for(running: &[smix_adb::EmulatorProcess], avd: &str, udid: &str) -> Option<u32> {
    running
        .iter()
        .find(|p| p.avd == avd && p.serial().as_deref() == Some(udid))
        .map(|p| p.pid)
}

#[cfg(test)]
mod tests {
    use super::{identity_of, not_recorded, record_emulator_process, started_for};
    use std::os::unix::process::CommandExt;
    use std::time::{Duration, Instant};

    /// The next boot of a serial finds somebody's own emulator on it.
    #[test]
    fn a_boot_is_not_kept_for_another_emulator_on_its_port() {
        use smix_lease::Resource;
        use smix_lease::store::{LeaseDir, add_resource, identify_self, read, record_boot};
        use smix_lease::{Lease, Row};
        const SERIAL: &str = "emulator-6690";
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let runs = identify_self();
        let mut quit = runs.clone();
        quit.started_at = "Thu Jan  1 00:00:00 1970".into();
        let kept_of = |proc: smix_lease::ProcIdentity| {
            let row = Resource::Emulator {
                avd: "phone".into(),
                console_log: None,
                proc: Some(proc),
            };
            record_boot(&leases, SERIAL, true).expect("a boot");
            add_resource(&leases, SERIAL, row).expect("its emulator");
            super::of_the_one_there(&leases, SERIAL, None);
            read(&leases, SERIAL)
                .expect("read")
                .map_or(0, |lease| lease.known_resources().count())
        };
        assert_eq!(kept_of(runs), 2, "the one smix started");
        assert_eq!(kept_of(quit.clone()), 0, "one that quit");

        // the process table does not read: the name alone is left to go by
        let unread = |avd: &str| {
            let row = |avd: &str, proc| Resource::Emulator {
                avd: avd.into(),
                console_log: None,
                proc,
            };
            record_boot(&leases, SERIAL, true).expect("a boot");
            add_resource(&leases, SERIAL, row("phone", Some(quit.clone()))).expect("a row");
            let judged = Err(super::NotOurs::Unread("a made-up reason".into()));
            let (write, said) =
                super::of_the_one_judged(&leases, SERIAL, Some(row(avd, None)), judged);
            let kept = read(&leases, SERIAL).expect("read").is_some();
            (write.is_some(), kept, said.unwrap_or_default())
        };
        let (write, kept, said) = unread("phone");
        assert!(!write && kept, "its process stays recorded");
        assert!(said.contains("was not read: a made-up reason"), "{said}");
        let another = unread("tablet");
        assert_eq!(another, (true, false, String::new()), "another AVD");

        // a setting stays with the AVD it was changed on
        let change = |setting: &str| smix_lease::environment::EnvChange {
            setting: setting.into(),
            before: "light".into(),
            app: None,
        };
        let changed = || smix_lease::environment::recorded(&leases, SERIAL).expect("read");
        let row = |avd: &str| Resource::Emulator {
            avd: avd.into(),
            console_log: None,
            proc: None,
        };
        for (there, keeps, says) in [
            (Some("phone"), 1, ""),
            (None, 1, ""),
            (
                Some("tablet"),
                0,
                "Before that run: appearance was \"light\"",
            ),
        ] {
            smix_lease::environment::record(&leases, SERIAL, change("appearance")).expect("record");
            add_resource(&leases, SERIAL, row("phone")).expect("a row");
            let (write, said) = super::the_recorded_one_quit(&leases, SERIAL, there.map(row));
            assert_eq!(write.is_some(), there.is_some(), "{there:?}");
            assert_eq!(changed().len(), keeps, "{there:?}");
            // whose they are stays known while who is there is not
            let lease = read(&leases, SERIAL).expect("read");
            let names_it = lease.is_some_and(|lease| {
                lease
                    .known_resources()
                    .any(|r| matches!(r, Resource::Emulator { .. }))
            });
            assert_eq!(names_it, there.is_none(), "{there:?}");
            let said = said.unwrap_or_default();
            assert_eq!(said.is_empty(), says.is_empty(), "{said}");
            assert!(said.contains(says), "{said}");
        }

        // a boot by smix keeps or tells them the same way
        for (avd, keeps) in [("phone", 1), ("tablet", 0)] {
            let left = Lease {
                device_id: SERIAL.into(),
                holder: quit.clone(),
                acquired_at: "2026-01-01T00:00:00Z".into(),
                heartbeat_at: "2026-01-01T00:00:00Z".into(),
                resources: vec![
                    Row::Known(row("phone")),
                    Row::Known(Resource::Environment {
                        changes: vec![change("appearance")],
                    }),
                ],
            };
            smix_lease::store::write(&leases, &left).expect("a ledger");
            let ours = super::BootClaim::ClaimAsOurs;
            let said = super::record_in(&leases, SERIAL, ours, Some(row(avd)));
            assert_eq!(changed().len(), keeps, "{avd}: {said:?}");
            assert_eq!(said.len(), 1 - keeps, "{avd}: {said:?}");
        }
    }

    /// An emulator smix just started can still be in the process table under
    /// the command line it had before its exec, which is its parent's. The
    /// identity recorded is the one read once it runs as the emulator.
    #[test]
    fn the_identity_recorded_is_the_emulator_s_after_its_exec() {
        let avd = format!("recorded-{}-avd", std::process::id());
        // a listing that names the AVD and port at a pid whose command line is
        // still the parent's: this test binary's own
        let before_exec = [smix_adb::EmulatorProcess {
            pid: std::process::id(),
            avd: avd.clone(),
            port: Some("6560".into()),
        }];
        let own = smix_lease::holder::identify_checked(std::process::id())
            .expect("this process is readable")
            .expect("this process runs")
            .cmd;
        let read = identity_of(&before_exec, &avd, "emulator-6560");
        assert_eq!(
            read,
            Err(format!(
                "process {}, listed as the emulator of {avd} on emulator-6560's port, \
                 read again runs `{own}`, which is not that emulator",
                std::process::id()
            )),
            "an identity was read before the exec"
        );

        let dir = tempfile::tempdir().expect("a temp dir is available in tests");
        // read by the shell, never executed itself: the shell under its name
        // is what makes the process an emulator's
        let stand_in = dir.path().join("qemu-system-stand-in");
        std::fs::write(&stand_in, "while :; do sleep 1; done\n").expect("writable");
        let mut child = std::process::Command::new("/bin/sh")
            .arg0(&stand_in)
            .arg(&stand_in)
            .args(["-avd", &avd, "-port", "6560"])
            .spawn()
            .expect("sh runs");
        let until = Instant::now() + Duration::from_secs(10);
        let read = loop {
            if let Ok(read) = identity_of(&smix_adb::emulator_processes(), &avd, "emulator-6560") {
                break read;
            }
            assert!(Instant::now() < until, "the stand-in was never listed");
            std::thread::sleep(Duration::from_millis(10));
        };
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(read.pid, child.id());
        assert!(
            read.cmd.contains("qemu-system-stand-in") && read.cmd.contains(&avd),
            "the identity is not the stand-in's after its exec: {read:?}"
        );
    }

    /// A boot whose emulator is not in the process table under its AVD and
    /// port says so in its result, naming the device: nothing is recorded,
    /// and the ledger is not reached for.
    #[test]
    fn a_process_that_was_not_recorded_is_said_with_its_device() {
        let avd = format!("never-started-{}-avd", std::process::id());
        let said = record_emulator_process("emulator-6562", &avd, std::path::Path::new("console"));
        assert_eq!(
            said.as_deref(),
            Some(
                format!(
                    "which process emulator-6562 is was not recorded in the device ledger: \
                     no process in the process table is the emulator of {avd} on \
                     emulator-6562's port. smix will not end that process by its pid"
                )
                .as_str()
            )
        );
    }

    /// A malformed ledger's error ends in a full stop of its own; the
    /// sentence has one, not two.
    #[test]
    fn a_ledger_error_ending_in_a_full_stop_is_not_given_a_second() {
        let error = smix_lease::store::LeaseError::Malformed {
            path: "ledger.json".into(),
            detail: "expected value".into(),
        };
        let why = error.to_string();
        assert!(why.ends_with("under another name."), "{why}");
        let said = not_recorded("emulator-6562", &why);
        assert!(
            said.ends_with("under another name. smix will not end that process by its pid"),
            "{said}"
        );
        assert!(!said.contains(".."), "{said}");
    }

    #[test]
    fn the_process_recorded_is_the_one_of_this_avd_on_this_port() {
        let table = [
            (11, "/sdk/emulator/emulator -avd phone -port 6560"),
            (
                12,
                "/sdk/qemu/qemu-system-aarch64-headless -avd phone_2 -port 6556",
            ),
            (
                13,
                "/sdk/qemu/qemu-system-aarch64-headless -avd phone -port 6560 -no-window",
            ),
            (
                14,
                "/sdk/qemu/qemu-system-aarch64-headless -avd tab -port 6558",
            ),
            (15, "/sdk/qemu/qemu-system-aarch64-headless -avd phone"),
        ];
        let running: Vec<_> = table
            .iter()
            .filter_map(|&(pid, cmd)| {
                let args: Vec<String> = cmd.split(' ').map(str::to_owned).collect();
                smix_adb::emulator_process(pid, &args)
            })
            .collect();
        assert_eq!(running.len(), 4, "the launcher is not an emulator");
        assert_eq!(started_for(&running, "phone", "emulator-6560"), Some(13));
        assert_eq!(started_for(&running, "phone_2", "emulator-6556"), Some(12));
        assert_eq!(started_for(&running, "tab", "emulator-6558"), Some(14));
        // this AVD's name is the start of another's, on the other's port
        assert_eq!(started_for(&running, "phone", "emulator-6556"), None);
        // the port of another AVD's emulator
        assert_eq!(started_for(&running, "tab", "emulator-6560"), None);
        assert_eq!(started_for(&running, "pho", "emulator-6560"), None);
    }
}
