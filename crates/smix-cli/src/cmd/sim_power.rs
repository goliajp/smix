//! The sim-power family: boot, shut down, erase, create and delete devices.

use crate::CliError;
use crate::SimAction;
use crate::adb_knows;
use crate::alias_needs_identity_check;
use crate::boot_avd;
use crate::boot_cold;
use crate::boot_lock;
use crate::boot_record;
use crate::boot_said;
use crate::boot_unlock;
use crate::budget;
use crate::budget_cmd;
use crate::cleanup_cmd;
use crate::device_kind_of;
use crate::device_ownership::EmulatorState;
use crate::device_ownership::boot_claim;
use crate::device_resolve::running_unread;
use crate::emulator_address_refusal;
use crate::emulator_alias_address;
use crate::emulator_away;
use crate::emulator_console_path;
use crate::free_console_serial;
use crate::load_registry;
use crate::lookup_registered;
use crate::outcome::changes;
use crate::resolve_device;
use crate::sim_create;
use crate::sim_delete;
use crate::sim_read_back;
use crate::sim_repair;
use crate::sim_shutdown;
use smix_simctl::SimctlClient;
use std::process::ExitCode;
pub(crate) async fn sim(simctl: SimctlClient, action: SimAction) -> Result<ExitCode, CliError> {
    match action {
        SimAction::Boot {
            device,
            cold,
            window,
            wait_ms,
            unlock_pin,
        } => {
            let wait = std::time::Duration::from_millis(wait_ms);
            return boot_sim(simctl, device, cold, window, wait, unlock_pin.map(|p| p.0)).await;
        }
        SimAction::Shutdown { device } => {
            let (id, off) = match emulator_away::shutdown(&device).await? {
                Some(ended) => {
                    let (verified, ended_pid) = (ended.verified, Some(ended.pid));
                    let off = sim_shutdown::Off {
                        verified,
                        ended: ended_pid,
                    };
                    (ended.serial, off)
                }
                None => {
                    let udid = resolve_device(&device)?;
                    let emulator =
                        device_kind_of(&device) == smix_simctl::registry::DeviceKind::Emulator;
                    let off = sim_shutdown::shutdown(&simctl, &udid, emulator).await?;
                    (udid, off)
                }
            };
            let done =
                changes::SIM_SHUTDOWN.done(sim_read_back::device(&device, &id), off.verified);
            match off.ended {
                None => done.print(),
                Some(pid) => done
                    .after(&crate::outcome::fields!({
                        "endedBy": "process", "pid": pid, "snapshotSaved": false,
                    }))
                    .print(),
            }
        }
        SimAction::Erase { device } => {
            let udid = resolve_device(&device)?;
            simctl.erase(&udid).await?;
            println!("erased: {udid}");
            changes::SIM_ERASE
                .done(sim_read_back::device(&device, &udid))
                .print();
        }
        SimAction::Budget(args) => {
            budget_cmd::budget(args).await?;
        }
        SimAction::Repair { device } => {
            let udid = resolve_device(&device)?;
            let acted_on = sim_read_back::device(&device, &udid);
            let read = sim_repair::repair(&simctl, &udid).await?;
            let removed = read
                .store_removed
                .then(|| crate::outcome::fields!({ "storeRemoved": true }));
            crate::outcome::changes::SIM_REPAIR
                .done(acted_on, read.verified)
                .after_read(removed.as_ref())
                .print();
        }
        SimAction::Create(args) => sim_create::run(&simctl, args).await?,
        SimAction::Delete { device } => sim_delete::run(&simctl, &device).await?,
        _ => unreachable!("cmd::sim routes only this family's verbs here"),
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) async fn boot_sim(
    simctl: SimctlClient,
    device: String,
    cold: bool,
    window: bool,
    wait: std::time::Duration,
    unlock_pin: Option<String>,
) -> Result<ExitCode, CliError> {
    // a flag no device of this kind takes is refused from the kind alone,
    // before the boot's housekeeping and before the device is looked for
    let kind = device_kind_of(&device);
    let for_its_kind = (kind != smix_simctl::registry::DeviceKind::Emulator)
        .then(|| boot_cold::boot_refusal(&device, kind, false, cold, window));
    if let Some(refused) = for_its_kind.flatten() {
        return Err(refused);
    }
    let unlock_pin = boot_unlock::credential(&device, kind, unlock_pin)?;
    let emulator = kind == smix_simctl::registry::DeviceKind::Emulator;
    if let Some(why) = crate::host::host().adb_unread().filter(|_| emulator) {
        return Err(CliError::host(running_unread(&device, why)));
    }
    cleanup_cmd::reclaim(false, emulator.then_some(&device)).await?;
    budget::check_boot(&device, wait).await?;
    if let Some(code) = boot_lock::boot_under_lock(&device, unlock_pin.as_deref())? {
        return Ok(code);
    }
    // "where should this start", not "where is it": the port
    // comes from the row, since `resolve_device` refuses an
    // emulator alias whose AVD is not running.
    let registered = lookup_registered(&device);
    let booting_emulator = registered
        .as_ref()
        .is_some_and(|s| s.kind == smix_simctl::registry::DeviceKind::Emulator)
        && alias_needs_identity_check(&device);
    let udid = if booting_emulator {
        let sim = registered.as_ref().expect("checked above");
        let found = emulator_alias_address(&device, sim)?;
        match emulator_away::returned_for_boot(&device, sim, found).await? {
            smix_simctl::registry::EmulatorAddress::At { serial }
            | smix_simctl::registry::EmulatorAddress::MovedTo { serial, .. } => serial,
            smix_simctl::registry::EmulatorAddress::NotRunning {
                avd,
                slot_now: Some(other),
            } => {
                // the registered port is somebody else's AVD now
                // (the identity is the name): start on a free one
                let serial = free_console_serial()?;
                eprintln!(
                    "note: {device} was registered on {}, which is \
                     running `{other}` today; starting `{avd}` on \
                     {serial} instead",
                    sim.udid
                );
                serial
            }
            smix_simctl::registry::EmulatorAddress::NotRunning { .. }
            | smix_simctl::registry::EmulatorAddress::NotAnswering { .. } => sim.udid.clone(),
            addr @ smix_simctl::registry::EmulatorAddress::NoIdentityRecorded { .. } => {
                return Err(emulator_address_refusal(&device, sim, addr));
            }
        }
    } else {
        resolve_device(&device)?
    };
    // an emulator starts by AVD name (written at registration);
    // the serial is what answers once it is up
    let running = kind == smix_simctl::registry::DeviceKind::Emulator
        && (adb_knows(&udid)?
            || emulator_away::returned_to_port(&device, &udid, async || {
                budget::check_boot(&device, std::time::Duration::ZERO).await
            })
            .await?);
    if let Some(refused) = boot_cold::boot_refusal(&device, kind, running, cold, window) {
        return Err(refused);
    }
    if kind == smix_simctl::registry::DeviceKind::Emulator {
        let already = running;
        let claim = boot_claim(if already {
            EmulatorState::AlreadyRunning
        } else {
            EmulatorState::WasOff
        });
        // why the process of an emulator smix started was not recorded
        let mut unrecorded = None;
        let mut avd_unread = None;
        // the kernel that answered as booted, before any call of smix's own
        let seen = if !already {
            let book = load_registry().registry;
            let at_port: Vec<(&str, &str)> = book
                .all()
                .filter(|(_, s)| s.udid.eq_ignore_ascii_case(&udid))
                .filter_map(|(alias, s)| s.avd_name().map(|avd| (alias, avd)))
                .collect();
            let named = booting_emulator
                .then(|| registered.as_ref().map(|s| s.avd_name()))
                .flatten();
            let avd = boot_avd::avd_to_start(&device, &udid, named, &at_port)?;
            let adb = smix_adb::AdbClient::new();
            let console = emulator_console_path(&avd)?;
            let from = if cold {
                smix_adb::BootFrom::Cold
            } else {
                smix_adb::BootFrom::Snapshot
            };
            let started = if window {
                adb.start_emulator_on_with(&avd, &udid, &console, from)
            } else {
                adb.start_emulator_on_without_window(&avd, &udid, &console, from)
            };
            started.map_err(|e| {
                use smix_adb::EmulatorStartError as E;
                let cause = match &e {
                    // the serial passed the address checks above; one with no
                    // console port left is smix's own reading gone wrong
                    E::NotAConsoleSerial { .. } => smix_error::Cause::Smix,
                    // no SDK, or the console log or the program could not be made
                    E::NoSdk | E::Spawn(_) => smix_error::Cause::Host,
                };
                CliError::said(cause, e.to_string())
            })?;
            // recorded before the wait, which a Ctrl-C the emulator
            // outlives may cut; withdrawn below if it never comes up
            boot_record::record_emulator_boot(
                &udid,
                claim,
                Some(smix_lease::Resource::Emulator {
                    avd: avd.clone(),
                    console_log: Some(console.display().to_string()),
                    proc: None,
                }),
            );
            let ready = adb
                .wait_for_boot(&udid, std::time::Duration::from_secs(180))
                .await;
            match ready {
                Ok(held) => {
                    unrecorded = boot_record::record_emulator_process(&udid, &avd, &console);
                    Ok(held)
                }
                Err(e) => {
                    // on record first: one that hangs without adb is ended by it
                    unrecorded = boot_record::record_emulator_process(&udid, &avd, &console);
                    let stopped = match sim_shutdown::stop_emulator(&udid).await {
                        Ok(()) => {
                            boot_record::withdraw_emulator_boot(&udid);
                            "it has been stopped and the ledger no longer says \
                             smix booted it"
                                .to_string()
                        }
                        Err(stop) => format!(
                            "stopping it failed ({stop}), so the ledger still \
                             says smix booted it — `smix sim shutdown --device {udid}` \
                             once it answers{}",
                            unrecorded.map(|why| format!("; {why}")).unwrap_or_default()
                        ),
                    };
                    // the wait fails one way: the emulator smix started
                    // did not report a boot that held before its time ran out
                    let said = format!(
                        "{avd} was started and {udid} did not come up \
                         within 180s: {e}\n\
                         {stopped}. What the emulator printed is in {}",
                        console.display()
                    );
                    return Err(CliError::said(smix_error::Cause::Device, said));
                }
            }
        } else {
            // found running: its name tells this ledger from the next AVD on the port
            let (identity, unread) = boot_record::found_running_named(&udid).await;
            avd_unread = unread;
            boot_record::record_emulator_boot(&udid, claim, identity);
            boot_said::boot_id_now(&udid).await
        };
        let booted = boot_said::Booted { seen, unrecorded };
        return boot_said::finish_emulator(
            &simctl,
            &device,
            &udid,
            booted,
            unlock_pin.as_deref(),
            avd_unread,
        )
        .await;
    }
    // Wait for the device to finish booting, not just to accept
    // the boot. `simctl boot` returns while CoreSimulator is
    // still bringing the render surfaces up, and a device in
    // that state answers "Booted" to a listing while
    // `simctl io … screenshot` fails with "Timeout waiting for
    // screen surfaces" and `recordVideo` produces a zero-byte
    // file it reports as written. Printing "booted" then is a
    // statement that is not yet true, and everything the next
    // command does with the device fails in ways that do not
    // name this as the cause.
    // Recorded wherever the shell stands: who booted a
    // device is a fact about the machine.
    smix_capsule::simulator_boot::boot_and_record(
        &simctl,
        &udid,
        std::time::Duration::from_secs(120),
    )
    .await
    .map_err(CliError::not_booted)?;
    boot_said::finish_simulator(&simctl, &device, &udid).await
}
