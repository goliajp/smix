//! smix — AI-native iOS Simulator automation CLI (binary entry).
//!
//! `smix sim` is the sole device-control surface — raw `simctl` is not
//! expected in workflows. Every device argument accepts an explicit
//! UDID or an alias recorded in this machine's registry (resolved
//! deterministically by `smix_simctl::registry`; never against the live
//! simulator set). Unwrapped long-tail subcommands go through
//! `smix sim exec`, which keeps simctl's original argument shape and
//! injects the resolved UDID.

// Every `print!` / `println!` in this crate is these, not std's: they are
// defined before the modules below so textual scoping hands them to all of
// them. std's versions panic when the reader has gone (SP1) — see
// `write_stdout`.
macro_rules! print {
    ($($arg:tt)*) => { $crate::write_stdout(format_args!($($arg)*)) };
}
macro_rules! println {
    () => { $crate::write_stdout(format_args!("\n")) };
    ($($arg:tt)*) => { $crate::write_stdout(format_args!("{}\n", format_args!($($arg)*))) };
}

mod act;
mod boot_lock;
mod budget;
mod budget_cmd;
mod cleanup_cmd;
mod command_devices;
mod footprint;
mod host;
mod host_files;
mod host_remote;
mod host_view;
mod process_entry;
mod settings_cmd;
mod sim_device;
use sim_device::sim_action_device;
mod settle_flags;
mod status_cmd;
use settle_flags::settle_from_flags;
mod accessibility_cmd;
mod annotation_spec;
mod appearance_cmd;
mod authoring;
mod bench;
mod boot_avd;
mod boot_cold;
mod boot_record;
mod boot_unlock;
mod capsule;
mod capsule_down;
mod crown_cmd;
mod describe_cmd;
mod drag_cmd;
mod fill_secret;
mod hover_cmd;
mod keyboard_cmd;
mod locale_cmd;
mod lock_cmd;
mod log_sources;
mod navigation_cmd;
mod notification_cmd;
mod orientation_cmd;
mod permission_cmd;
mod pinch_cmd;
mod platform;
mod push_cmd;
mod runner_target;
mod scope_lease;
mod scope_text;
use runner_target::{project_key, runner_dial_port, runner_dial_target};
mod app_data_cmd;
mod sim_crashes;
mod swipe_cmd;
mod terminate_cmd;
mod tree_cmd;
mod tree_note;
mod window_cmd;
use platform::{RunPlatform, resolve_run_platform};
mod departures;
mod device_for;
mod device_hub;
mod device_in_use;
mod device_ownership;
mod env_orphans;
use device_ownership::{BootClaim, EmulatorState, boot_claim};
mod doctor_cmd;
mod down;
/// Distributed `smix run --nodes`: roster parsing, cross-node flow
/// sharding, readiness gate, ssh fan-out and merged reporting.
mod federation;
mod fence;
#[cfg(test)]
mod guide_gate;
mod init;
mod lease_action;
mod lease_cmd;
mod lease_words;
mod ledger_walk;
mod migrate_cmd;
mod parallel;
mod readiness;
mod record_cmd;
mod register_emulator;
mod run_device;
mod runner_down;
mod runner_list;
mod sim_create;
mod sim_create_ios;
mod sim_delete;
mod sim_launch;
mod sim_list;
mod sim_log;
mod sim_migrate;
mod sim_repair;
mod sim_shutdown;
mod sim_split;
mod teardown_gate;
use device_for::device_control_for;

mod script;

mod args;
pub(crate) use args::*;

use clap::Parser;
use smix_simctl::registry::{self, RegistryError, SimRegistry};
use smix_simctl::{DeviceControlError, SimctlClient};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Whether a device reference is asking "where is my device" rather
/// than naming a slot outright.
///
/// A caller who types `emulator-5556` has named the slot; answering
/// their literal with a refusal because some row in some checkout also
/// mentions that port would make `--device emulator-5556` unusable. The
/// identity question belongs to the alias path, which is where P1 lives.
fn alias_needs_identity_check(device_ref: &str) -> bool {
    !registry::is_emulator_serial(device_ref) && !registry::is_udid(device_ref)
}

/// Where an emulator smix starts writes its console: one file per start,
/// in this machine's directory.
///
/// Per start and not per AVD, because the file that matters is the one
/// from the run that died, and a restart would overwrite it.
fn emulator_console_path(avd: &str) -> Result<std::path::PathBuf, CliError> {
    let root = smix_lease::store::machine_root().ok_or_else(|| {
        CliError::Other(
            "no machine-level directory to keep the emulator's console in — neither \
             HOME nor XDG_DATA_HOME is set"
                .to_string(),
        )
    })?;
    let stamp = smix_lease::store::now_rfc3339().replace(':', "-");
    Ok(root
        .join("emulator-console")
        .join(format!("{avd}-{stamp}.log")))
}

/// A serial nothing answers on, for an AVD whose registered port is taken.
///
/// The candidates come from the ports adb already lists; each is then
/// asked of the OS, because a port can be held by something adb does not
/// list — an emulator still starting, or one wedged on its way out.
fn free_console_serial() -> Result<String, CliError> {
    let taken: Vec<u16> = smix_adb::AdbClient::new()
        .live_devices()
        .unwrap_or_default()
        .iter()
        .filter_map(|(serial, _)| serial.strip_prefix("emulator-")?.parse().ok())
        .flat_map(|p: u16| [p, p + 1])
        .collect();
    smix_adb::AdbClient::console_port_candidates(&taken)
        .into_iter()
        .find(|p| {
            std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()
                && std::net::TcpListener::bind(("127.0.0.1", p + 1)).is_ok()
        })
        .map(|p| format!("emulator-{p}"))
        .ok_or_else(|| {
            CliError::Other(
                "every emulator console port adb scans (5554–5682) is in use".to_string(),
            )
        })
}

/// Turn an emulator alias into the serial that emulator answers on today.
///
/// `emulator-<port>` is a slot. The row records one, and on 2026-09-23
/// the row for `sim-smix-android-01` recorded `emulator-5554` while that
/// port was answering for a consumer's `qip-consumer-36` — so every
/// alias-driven install, flow and `runner up` would have gone to their
/// device. Registration has written the AVD name down since emulators
/// became registrable, and `smix sim boot` starts the device by it;
/// this is the other half, which was missing: reading it back.
fn emulator_alias_address(
    sim: &smix_simctl::registry::RegisteredSim,
) -> smix_simctl::registry::EmulatorAddress {
    host::host().emulator_address(sim)
}

/// What to say when an emulator alias cannot be turned into a device.
///
/// One wording, read by both the driving path and `sim boot`: they refuse
/// for the same two reasons, and two copies of a sentence drift.
fn emulator_address_refusal(
    device_ref: &str,
    sim: &smix_simctl::registry::RegisteredSim,
    addr: smix_simctl::registry::EmulatorAddress,
) -> CliError {
    use smix_simctl::registry::EmulatorAddress;
    CliError::Other(match addr {
        EmulatorAddress::NotRunning {
            avd,
            slot_now: Some(other),
        } => format!(
            "{device_ref} names the AVD `{avd}`, which is not running. {} is running \
             `{other}` — a different device that happens to hold the port this alias \
             was registered on. Start yours with `smix sim boot {device_ref}`.",
            sim.udid
        ),
        EmulatorAddress::NotRunning {
            avd,
            slot_now: None,
        } => format!(
            "{device_ref} names the AVD `{avd}`, which is not running. \
             Start it with `smix sim boot {device_ref}`."
        ),
        EmulatorAddress::NoIdentityRecorded { serial } => format!(
            "{device_ref} records the port {serial} and nothing else, and a port is \
             whichever emulator booted into it first — it may be somebody else's \
             today. Register it once while yours is running and the AVD name is \
             kept: `smix sim register {device_ref} --udid {serial} --kind emulator`."
        ),
        // Both of these are answers, not refusals; the callers take them
        // before ever asking for a sentence.
        EmulatorAddress::At { serial } | EmulatorAddress::MovedTo { serial, .. } => format!(
            "{device_ref} resolves to {serial}; this is not a refusal and nothing \
             should have asked for one"
        ),
    })
}

/// Resolve a device ref to the identifier its platform addresses it by.
///
/// An alias is answered by this machine's registry, or by a checkout's
/// legacy book when only that holds it; when the two give the alias to
/// different devices it is refused, naming both (§9 #9). A raw UDID used
/// to short-circuit straight through, and that was the hole: an
/// identifier nobody registered went past every gate and reached an
/// executor, where it was stopped only if that executor happened not to
/// recognise it. `simctl` does not recognise a phone, so for a while
/// nothing bad came of it — but `devicectl` does, and it can uninstall.
/// So a raw UDID now has to be one of ours: either registered, or a
/// simulator the platform itself lists.
fn resolve_device(device_ref: &str) -> Result<String, CliError> {
    let addressed = address(device_ref)?;
    if addressed.alias.is_some() {
        note_if_unmigrated(host::host().registry(), device_ref);
    }
    Ok(addressed.id)
}

/// Which device `device_ref` is, refused when it may not be addressed;
/// an emulator alias running on another slot than it was registered on
/// says so.
fn address(device_ref: &str) -> Result<smix_target::Addressed, CliError> {
    use smix_target::TargetError;
    match host::host().address(device_ref) {
        Ok(a) => {
            if let Some(recorded) = &a.moved_from {
                eprintln!(
                    "note: {device_ref} is running as {}, not the {recorded} it was \
                     registered on — an emulator serial is a port, and this one took a \
                     different one this time",
                    a.id
                );
            }
            Ok(a)
        }
        Err(TargetError::Registry(e)) => Err(e.into()),
        Err(TargetError::Emulator { sim, address, .. }) => {
            Err(emulator_address_refusal(device_ref, &sim, address))
        }
        Err(e) => Err(CliError::Other(e.to_string())),
    }
}

/// Resolve an Android device ref to the serial `adb` will be given.
///
/// The iOS side gets its addressability check inside [`resolve_device`],
/// because every iOS command goes through it. Android had no such place:
/// the serial went straight to `adb`, so "whichever phone happens to be
/// plugged in" was addressable by anyone who typed its serial — the exact
/// shape that put smix's runner on somebody's personal handset on
/// 2026-07-17.
///
/// Case is preserved rather than upper-cased the way UDIDs are: `adb`
/// serials are matched verbatim, and `EMULATOR-5554` is not a device.
fn resolve_android_serial(device_ref: &str) -> Result<String, CliError> {
    address(device_ref).map(|a| a.id)
}

/// Which platform's tooling addresses this device.
///
/// Read from the registry when it is there, and inferred only where the
/// inference is a consequence of an invariant rather than a guess:
/// `resolve_device` has, since C15, let a raw identifier through only
/// when the platform itself claims it — a simulator `simctl` lists or an
/// `emulator-<port>` serial. So an unregistered reference that reached
/// this point is one of those two, and nothing else.
fn device_kind_of(device_ref: &str) -> smix_simctl::registry::DeviceKind {
    classify_device(&load_registry().registry, device_ref)
}

/// What kind of device a ref names, given a registry to ask.
///
/// Split from [`device_kind_of`] so it can be checked against a
/// registry somebody wrote down. As one function it read whatever this
/// machine happened to have registered, and its test passed or failed
/// on that — which it did, the day the device records moved and a
/// registered `emulator-5554` started making the uppercase spelling
/// resolve to it.
fn classify_device(reg: &SimRegistry, device_ref: &str) -> smix_simctl::registry::DeviceKind {
    use smix_simctl::registry::DeviceKind;
    if let Some(sim) = reg.lookup(device_ref) {
        return sim.kind;
    }
    if registry::is_emulator_serial(device_ref) {
        return DeviceKind::Emulator;
    }
    DeviceKind::Simulator
}

/// Does `adb` list a device with this serial, ready to drive? Case is
/// preserved — `adb` matches serials verbatim.
fn adb_knows(serial: &str) -> bool {
    host::host().adb_knows(serial)
}

/// Which device kinds each `smix sim` verb can actually act on.
fn sim_verb_supports(action: &SimAction) -> Option<Vec<smix_simctl::registry::DeviceKind>> {
    use DeviceKind::{Emulator, Simulator};
    use smix_simctl::registry::DeviceKind;

    // Derived, not written down again. Every verb that is a
    // `DeviceControl` method takes its answer from the platform table,
    // which is reconciled against the implementations themselves.
    //
    // The two lists used to be kept apart, and by 10.2 they disagreed in
    // five places -- every one of them the CLI refusing something the
    // backend carries out. `launch`, `terminate` and `openurl` were
    // simulator-only while `AndroidDeviceControl` ran all three through
    // `am`; `install` excluded a registered iPhone after
    // `DevicectlClient::install` was wired; `keychain-reset` claimed one
    // the table refuses. A consumer met the first of those on a handset,
    // and read "this command runs through simctl" as a report that the
    // install they had just run had broken something.
    if let Some(table_action) = table_action_of(action) {
        return Some(
            DeviceKind::ALL
                .iter()
                .copied()
                .filter(|kind| {
                    smix_sdk::device_control::availability(table_action, *kind)
                        == Some(smix_sdk::device_control::Availability::Works)
                })
                .collect(),
        );
    }

    // What is left is the verbs that are not device-control methods, so
    // the table has no row to derive from. Exhaustive, deliberately:
    // adding a verb will not compile until somebody says which devices
    // it works on. The alternative is a hand-kept list of "the verbs I
    // remembered to check", which is how `capsule up` came to run
    // `simctl boot` against an emulator and sit there until it timed out
    // 120 seconds later, reporting the timeout rather than the mistake.
    //
    // `None`: no device, or the registry rather than a device. Both virtual
    // kinds power on and off; a phone's power state is never decided here.
    const POWERABLE: &[DeviceKind] = &[Simulator, Emulator];
    // simctl and nothing else: an emulator's counterparts are not wired
    // here, and pretending otherwise ends in a 120-second timeout.
    const SIMCTL: &[DeviceKind] = &[Simulator];
    Some(
        match action {
            // No device, or the registry rather than the device.
            SimAction::List { .. }
            | SimAction::Budget(_)
            | SimAction::Create(_)
            | SimAction::Register { .. }
            | SimAction::AllowDestructive { .. }
            | SimAction::Migrate { .. }
            | SimAction::Unregister { .. }
            | SimAction::Resolve { .. } => return None,

            SimAction::Boot { .. } | SimAction::Shutdown { .. } | SimAction::Delete { .. } => {
                POWERABLE
            }
            // both runners turn the display; both kinds have a night mode
            SimAction::Orientation(_) | SimAction::Appearance(_) => POWERABLE,
            // a phone's accessibility and language are its owner's
            SimAction::Accessibility(_) | SimAction::Settings(_) | SimAction::Locale(_) => POWERABLE,
            // a phone's notifications and pushes are its owner's
            SimAction::Push(_) | SimAction::Notification(_) | SimAction::Lock(_) => POWERABLE,
            // the navbar overlays; a phone's own navigation is its owner's
            SimAction::Navigation(_) => &[Emulator],
            // logcat; a phone's log is its owner's
            SimAction::Log(_) => &[Emulator],
            // a phone's windows are its owner's
            SimAction::Split(_) => &[Emulator],

            SimAction::Erase { .. }
            | SimAction::Repair { .. }
            | SimAction::Keyboard(_)
            | SimAction::Exec { .. }
            // A hinge exists on a foldable simulator, through CoreSimulator.
            | SimAction::Posture { .. } => SIMCTL,

            // Answered above, from the table.
            SimAction::Screenshot { .. }
            | SimAction::KeychainReset { .. }
            | SimAction::Uninstall { .. }
            | SimAction::ClearData(_)
            | SimAction::Install { .. }
            | SimAction::Reverse { .. }
            | SimAction::Wake { .. }
            | SimAction::StayAwake { .. }
            | SimAction::Frontmost { .. }
            | SimAction::Crashes { .. }
            | SimAction::Permission(_)
            | SimAction::Launch { .. }
            | SimAction::Terminate(_)
            | SimAction::Openurl { .. } => unreachable!("answered by the platform table"),
        }
        .to_vec(),
    )
}

/// Which entry of the platform table answers for this verb, if any.
///
/// Exhaustive on purpose, like its two neighbours: a new verb has to
/// say whether the table already holds a sentence for it.
///
/// Only `reverse` maps today, and the rest are `None` deliberately —
/// not because nothing else could. The generic sentence below says
/// "this command runs through simctl", which is true of the verbs that
/// do and false of any verb that does not; `reverse` is the first of
/// the second kind, and pointing it at the table is what keeps the
/// refusal honest. Mapping the others is a change to what every one of
/// them says, and belongs with somebody reading each in turn.
fn table_action_of(action: &SimAction) -> Option<&'static str> {
    match action {
        SimAction::Reverse { .. } => Some("reverse_port"),
        SimAction::Wake { .. } => Some("wake"),
        SimAction::StayAwake { .. } => Some("set_stay_awake"),
        SimAction::Permission(_) => Some("set_permission"),
        SimAction::Frontmost { .. } => Some("frontmost_app"),
        SimAction::Crashes { .. } => Some("crash_reports"),
        // The lifecycle verbs. Each has a row because each is a
        // `DeviceControl` method with real implementations behind it,
        // and pointing at the row is what stopped the CLI keeping a
        // second opinion about where they work.
        SimAction::Launch { .. } => Some("launch"),
        SimAction::Terminate(_) => Some("terminate"),
        SimAction::Install { .. } => Some("install"),
        SimAction::Uninstall { .. } => Some("uninstall"),
        SimAction::ClearData(_) => Some("clear_app_sandbox"),
        SimAction::Openurl { .. } => Some("open_url"),
        SimAction::Screenshot { .. } => Some("screenshot"),
        SimAction::KeychainReset { .. } => Some("keychain_reset"),
        // No row, because none of these is a `DeviceControl` method:
        // powering a device, erasing it, turning it, and the device
        // settings. Their refusals are built from their own support
        // list instead, by `refusal_for`.
        SimAction::Posture { .. } | SimAction::Orientation(_) => None,
        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register { .. }
        | SimAction::Resolve { .. }
        | SimAction::Migrate { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive { .. }
        | SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Delete { .. }
        | SimAction::Erase { .. }
        | SimAction::Repair { .. }
        | SimAction::Appearance(_)
        | SimAction::Accessibility(_)
        | SimAction::Settings(_)
        | SimAction::Navigation(_)
        | SimAction::Locale(_)
        | SimAction::Keyboard(_)
        | SimAction::Push(_)
        | SimAction::Notification(_)
        | SimAction::Lock(_)
        | SimAction::Log(_)
        | SimAction::Split(_)
        | SimAction::Exec { .. } => None,
    }
}

/// Refuse a verb this device kind has no path for, naming what does.
fn guard_sim_verb(action: &SimAction, device: &str) -> Result<(), CliError> {
    let Some(kinds) = sim_verb_supports(action) else {
        return Ok(());
    };
    let kind = device_kind_of(device);
    if kinds.contains(&kind) {
        return Ok(());
    }
    Err(CliError::Other(refusal_for(action, device, kind)))
}

/// What to say when a verb has no path on this kind of device.
///
/// Split from [`guard_sim_verb`] so the sentence can be read without a
/// registry: the guard resolves the kind from whatever this machine has
/// recorded, and a test of the wording that went through it would pass
/// or fail on that.
fn refusal_for(
    action: &SimAction,
    device: &str,
    kind: smix_simctl::registry::DeviceKind,
) -> String {
    use smix_simctl::registry::DeviceKind;
    // The table's own words when it has them: it is where every other
    // refusal's wording lives, and it says why *this* device cannot and
    // where the caller should go instead.
    if let Some(table_action) = table_action_of(action)
        && let Some(smix_sdk::device_control::Availability::RefusedByName { why, instead }) =
            smix_sdk::device_control::availability(table_action, kind)
    {
        return format!("{device} cannot do this: {why}\nInstead: {instead}");
    }
    // What is left has no row, so the sentence is built from the verb's
    // own support list rather than asserting a tool.
    //
    // It used to say "this command runs through simctl", which is true
    // of the six verbs that do and false of every verb that does not,
    // and it carried a line about `runner up` on any Android device --
    // advice about a different verb entirely. A consumer ran
    // `smix sim launch` after installing an app, met that paragraph, and
    // read it as a report that the install had taken their runner down.
    let name_of = |kind| match kind {
        DeviceKind::Simulator => "an iOS Simulator",
        DeviceKind::Emulator => "an Android emulator",
        DeviceKind::PhysicalIos => "a physical iPhone or iPad",
        DeviceKind::PhysicalAndroid => "a physical Android device",
    };
    let works_on = sim_verb_supports(action)
        .unwrap_or_default()
        .into_iter()
        .map(name_of)
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{device} is {}, and this command has no path to it.\nIt works on: {works_on}.",
        name_of(kind)
    )
}

/// Where a device fact is written: this machine.
///
/// A simulator's UDID, its runtime version and whether destruction has
/// been allowed on it are facts about the machine, not about the tree
/// you happen to be standing in. This used to walk up from the working
/// directory, which is why four checkouts here each held their own
/// answer — and why on 2026-08-11 a runner on port 22087 was on the
/// books and invisible at the same time: the books were another
/// workspace's.
///
/// `SMIX_SIMS_JSON` still wins, and still means exactly one registry —
/// tests and gates use it to work against a registry of their own, and
/// a machine-level fallback under it would let the real one leak in.
fn registry_path() -> Result<PathBuf, CliError> {
    if let Some(p) = std::env::var_os("SMIX_SIMS_JSON") {
        return Ok(PathBuf::from(p));
    }
    SimRegistry::machine_dir().ok_or_else(|| {
        CliError::Other(
            "no machine-level place to keep device records — neither HOME nor \
             XDG_DATA_HOME is set. Set SMIX_MACHINE_DIR, or point \
             SMIX_SIMS_JSON at a registry."
                .into(),
        )
    })
}

/// The merged registry, from wherever this machine keeps device facts.
///
/// Delegates to the core resolution rather than repeating it: `smix
/// down` and `smix doctor` read the same records, and three callers
/// each deciding where the registry lives is how four checkouts came to
/// hold four answers in the first place.
fn load_registry() -> smix_simctl::registry::MergedRegistry {
    host::host().registry().clone()
}

/// Say so when a device is recorded in a checkout and not on this machine.
///
/// A record only one tree holds is a record the next tree cannot act on.
fn note_if_unmigrated(view: &smix_simctl::registry::MergedRegistry, device_ref: &str) {
    let Some(sim) = view.registry.lookup(device_ref) else {
        return;
    };
    let Some((alias, from)) = view.unmigrated.iter().find(|(alias, _)| {
        view.registry
            .lookup(alias)
            .is_some_and(|s| s.udid.eq_ignore_ascii_case(&sim.udid))
    }) else {
        return;
    };
    eprintln!(
        "note: `{alias}` is recorded in {} and not on this machine — another \
         checkout cannot see it. `smix sim migrate` moves it.",
        from.display()
    );
}

/// The one line `smix sim resolve` writes to stderr: which book answered.
fn resolution_line(
    device_ref: &str,
    sim: Option<&smix_simctl::registry::RegisteredSim>,
    source: &smix_simctl::registry::Source,
) -> String {
    use smix_simctl::registry::Source;
    let book = match source {
        Source::Machine(p) => format!("this machine's registry ({})", p.display()),
        Source::Checkout(p) => format!(
            "{} — a checkout's legacy book, read and never written; `smix sim migrate` \
             records it on this machine",
            p.display()
        ),
        Source::Named(p) => format!("the registry SMIX_SIMS_JSON names ({})", p.display()),
        Source::Literal => {
            return format!("{device_ref} is an identifier itself; no registry was consulted");
        }
    };
    match sim.and_then(|s| s.avd_name()) {
        Some(avd) => format!("resolved `{device_ref}` (AVD `{avd}`) from {book}"),
        None => format!("resolved `{device_ref}` from {book}"),
    }
}

/// `smix sim resolve --json`: the shape a harness reads instead of a file.
fn resolution_json(
    device_ref: &str,
    id: &str,
    resolved: Option<&smix_simctl::registry::Resolved>,
    sim: Option<&smix_simctl::registry::RegisteredSim>,
    source: &smix_simctl::registry::Source,
) -> serde_json::Value {
    use smix_simctl::registry::Source;
    let (kind, path) = match source {
        Source::Machine(p) => ("machine", Some(p)),
        Source::Checkout(p) => ("checkout", Some(p)),
        Source::Named(p) => ("named", Some(p)),
        Source::Literal => ("literal", None),
    };
    let mut v = serde_json::json!({
        "ref": device_ref,
        "id": id,
        "alias": resolved.map_or(device_ref, |r| r.alias.as_str()),
        "source": { "kind": kind, "path": path.map(|p| p.display().to_string()) },
        "deviceKind": sim.map(|s| {
            serde_json::to_value(s.kind).expect("a unit enum with derived Serialize always serialises")
        }),
    });
    if let Some(avd) = sim.and_then(|s| s.avd_name()) {
        v["avd"] = serde_json::Value::String(avd.to_string());
    }
    v
}

/// Best-effort `RegisteredSim` lookup. Returns `None` (not an error)
/// when the device was given as a raw UDID with no registry entry for
/// it — `smix sim boot <unregistered-udid>` is legitimate.
fn lookup_registered(device_ref: &str) -> Option<smix_simctl::registry::RegisteredSim> {
    host::host().registered(device_ref).cloned()
}

/// Set once stdout's reader has gone; every later write is dropped.
static STDOUT_READER_LEFT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// What `print!` and `println!` do in this crate.
///
/// A reader that stops reading (`smix sim list | head -1`) is not a
/// failure of the work: smix stops writing and finishes, and the exit code
/// reports the work. SIGPIPE's default would also kill smix when a child it
/// feeds on stdin exits early, and exiting at once would leave a device
/// halfway through a flow. No command relies on SIGPIPE to stop.
///
/// Any other write error is std's panic, unchanged.
fn write_stdout(args: std::fmt::Arguments<'_>) {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    if STDOUT_READER_LEFT.load(Ordering::Relaxed) {
        return;
    }
    if let Err(e) = std::io::stdout().lock().write_fmt(args) {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            STDOUT_READER_LEFT.store(true, Ordering::Relaxed);
            return;
        }
        panic!("failed printing to stdout: {e}");
    }
}

fn main() -> ExitCode {
    process_entry::run(run_main())
}

async fn run_main() -> ExitCode {
    let cli: Cli = fill_secret::parse_or_exit();
    if let Some(host) = cli.host.as_deref() {
        return host_remote::run(host, &cli.cmd, &std::env::args().collect::<Vec<_>>());
    }
    if let Err(e) = status_cmd::adopt_owner(cli.owner.as_deref()) {
        eprintln!("error: {e}");
        return ExitCode::from(2);
    }
    match run(cli).await {
        Ok(code) => code,
        Err(CliError::DeviceInUse(e)) => {
            eprintln!("error: {e}");
            ExitCode::from(device_in_use::EXIT_CODE)
        }
        Err(e) => runner_target::fail(&e.to_string()),
    }
}

/// The command as typed, verb and first argument: `smix sim boot`,
/// `smix run flows/login.yaml`. Enough to say who noticed something.
fn invoked_as() -> String {
    let args: Vec<String> = std::env::args().skip(1).take(2).collect();
    format!("smix {}", args.join(" "))
}

async fn run(cli: Cli) -> Result<ExitCode, CliError> {
    // Enable subprocess-ring persistence so
    // `/diagnostic/dump` payloads survive supervisor cycles that used
    // to wipe the in-memory ring. Best-effort — a machine with no home
    // for smix's data is a no-op.
    if let Some(diag_root) = smix_lease::store::machine_root() {
        // One store directory for all three. They used to be three JSON
        // files here; passing the old filenames still worked (the store
        // resolves a `.json` path to its parent) but it read as though
        // smix still wrote them.
        smix_simctl::set_subprocess_ring_persist_path(diag_root.clone());
        // resetAppData counter persistence so
        // `smix diagnostic dump` (later, separate process) sees the
        // count from any prior `smix run` invocations.
        smix_simctl::set_reset_app_data_counters_persist_path(diag_root.clone());
        // Flow-attempts persistence for retry
        // attribution. `smix run` records per-flow attempts here,
        // `smix diagnostic dump` reads back for the `recent flows`
        // section.
        smix_simctl::set_flow_attempts_persist_path(diag_root);
    }

    // Before the verbs that touch devices, compare the ledgers with what
    // is here. A device that left while a ledger still described it is
    // kept as a fact by whichever of these runs next — the only moment
    // anything will ever notice.
    if matches!(
        cli.cmd,
        Cmd::Run { .. } | Cmd::Runner { .. } | Cmd::Sim { .. } | Cmd::Lease { .. }
    ) {
        departures::notice(&invoked_as()).await;
    }
    if let Some(code) = scope_lease::gate(&cli.cmd) {
        return Ok(code);
    }

    let simctl = SimctlClient::new();
    match cli.cmd {
        Cmd::Init { alias, device, app } => {
            cmd_init(&simctl, alias.as_deref(), device.as_deref(), app.as_deref()).await?
        }
        Cmd::Status { json } => return Ok(status_cmd::run(json).await),
        Cmd::Cleanup { dry_run, orphans } => {
            let owner = smix_lease::owners::current();
            return Ok(cleanup_cmd::run(owner.as_deref(), dry_run, orphans).await);
        }
        Cmd::Doctor {
            json,
            runner_port: port,
        } => doctor_cmd::cmd_doctor(&simctl, json, act::runner_port(port)?).await?,
        Cmd::Bench {
            update_baseline,
            current_file,
            baseline_file,
        } => {
            let default_baseline = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("bench")
                .join("baseline.json");
            let baseline_path = baseline_file.unwrap_or(default_baseline);
            bench::run(update_baseline, current_file.as_deref(), &baseline_path)
                .map_err(CliError::Other)?;
        }
        Cmd::Diagnostic { action } => cmd_diagnostic(action).await?,
        Cmd::Session { action } => cmd_session(action).await?,
        Cmd::Sim { action } => {
            // one gate for every `sim` verb, before any arm runs;
            // governance before transport, so the person is told the rule
            guard_destructive_action(&action)?;
            if let Some(device) = sim_action_device(&action) {
                guard_sim_verb(&action, device)?;
            }
            match action {
                SimAction::List { json, registered } => sim_list::run(json, registered).await?,
                SimAction::Migrate { from, dry_run } => sim_migrate::migrate(from, dry_run)?,
                SimAction::Unregister { alias } => {
                    let path = registry_path()?;
                    let sim = SimRegistry::unregister(&path, &alias)
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    host::forget();
                    println!("forgot `{alias}` -> {} in {}", sim.udid, path.display());
                }
                SimAction::Resolve { device, json } => {
                    let id = resolve_device(&device)?;
                    let view = load_registry();
                    let resolved = view.resolve_ref(&device).ok();
                    let sim = view.registry.lookup(&device);
                    let source = resolved
                        .as_ref()
                        .map_or(smix_simctl::registry::Source::Literal, |r| r.source.clone());
                    if json {
                        println!(
                            "{}",
                            resolution_json(&device, &id, resolved.as_ref(), sim, &source)
                        );
                    } else {
                        eprintln!("{}", resolution_line(&device, sim, &source));
                        println!("{id}");
                    }
                }
                SimAction::Register {
                    alias,
                    udid,
                    locale,
                    runner_port,
                    kind,
                    name,
                    avd,
                } => {
                    let kind = kind.to_registry();
                    let udid = registry::canonical_identifier(kind, &udid);
                    registry::identifier_fits(kind, &udid)
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    if kind == smix_simctl::registry::DeviceKind::Emulator {
                        register_emulator::register(
                            &alias,
                            &udid,
                            avd.as_deref(),
                            name,
                            locale,
                            runner_port,
                            kind,
                        )
                        .await?;
                        return Ok(std::process::ExitCode::SUCCESS);
                    }
                    if avd.is_some() {
                        return Err(CliError::Other(
                            "--avd names an Android emulator's AVD; pass --kind emulator".into(),
                        ));
                    }
                    // A physical device is taken as given.
                    //
                    // simctl lists simulators and nothing else, so the
                    // lookup below would refuse every phone that exists. The
                    // identifier is whatever addresses it — a UDID for iOS,
                    // an adb serial for Android — and neither is checked
                    // against a catalogue, because there is no catalogue to
                    // check against. Registration is the deliberate act;
                    // that is the whole point of requiring it.
                    if kind.is_physical() {
                        let path = registry_path()?;
                        let outcome = SimRegistry::register(
                            &path,
                            &alias,
                            smix_simctl::registry::RegisteredSim {
                                device_name: name.unwrap_or_else(|| alias.clone()),
                                udid: udid.clone(),
                                runtime: String::new(),
                                device_type: String::new(),
                                avd_name: None,
                                locale,
                                runner_port,
                                kind,
                                // Never on by registration. Allowing
                                // destruction has to be its own decision, or
                                // it is not a decision.
                                destructive_opt_in: false,
                            },
                        )?;
                        host::forget();
                        let verb = match outcome {
                            smix_simctl::registry::RegisterOutcome::Added => "registered",
                            smix_simctl::registry::RegisterOutcome::Updated => "updated",
                        };
                        println!(
                            "{verb}: {alias} → {udid} (physical device) in {}",
                            smix_simctl::registry::store_dir(&path).display()
                        );
                        println!(
                            "destructive actions are refused on it until \
                         `smix sim allow-destructive {alias}`"
                        );
                        return Ok(std::process::ExitCode::SUCCESS);
                    }
                    // The shape check that used to live here now runs above
                    // for every kind, and names the right world when it
                    // refuses — telling an Android user their serial "is not
                    // UDID-form" described the shape of a thing they were not
                    // registering.
                    let devices = simctl.list_devices().await?;
                    let device = devices
                        .iter()
                        .find(|d| d.udid.eq_ignore_ascii_case(&udid))
                        .ok_or_else(|| {
                            CliError::Other(format!(
                                "simctl knows no device {udid} — check `smix sim list`"
                            ))
                        })?;
                    // The machine registry, which `open_store` creates on
                    // first write — register is the one verb that has to
                    // work before any registry exists. It used to fall
                    // back to `.smix/sims.json` in the working directory
                    // when that resolution failed, which meant a device
                    // record landing somewhere no other tree would ever
                    // read. There is no good place to put it silently.
                    let path = registry_path()?;
                    let outcome = SimRegistry::register(
                        &path,
                        &alias,
                        smix_simctl::registry::RegisteredSim {
                            device_name: device.name.clone(),
                            udid: device.udid.to_ascii_uppercase(),
                            runtime: device.runtime_identifier.clone(),
                            device_type: device.device_type_identifier.clone(),
                            avd_name: None,
                            locale,
                            runner_port,
                            // Not a guess: this record is built from what
                            // `simctl list devices` returned, and simctl only
                            // ever lists simulators. A physical device is
                            // registered by a different path.
                            kind: smix_simctl::registry::DeviceKind::Simulator,
                            destructive_opt_in: false,
                        },
                    )?;
                    host::forget();
                    let verb = match outcome {
                        smix_simctl::registry::RegisterOutcome::Added => "registered",
                        smix_simctl::registry::RegisterOutcome::Updated => "updated",
                    };
                    // The store, not `sims.json` — the file this used to
                    // name is no longer written, and pointing a user at it
                    // sends them to look at stale bytes or nothing at all.
                    println!(
                        "{verb}: {alias} → {} ({}) in {}",
                        device.udid,
                        device.name,
                        smix_simctl::registry::store_dir(&path).display()
                    );
                }
                SimAction::Boot {
                    device,
                    cold,
                    no_window,
                    window,
                    wait,
                    unlock_pin,
                } => {
                    cleanup_cmd::reclaim_left_behind(false)
                        .await
                        .map_err(CliError::Other)?;
                    budget::check_boot(&device, wait)
                        .await
                        .map_err(CliError::Other)?;
                    if let Some(code) =
                        boot_lock::boot_under_lock(&device).map_err(CliError::Other)?
                    {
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
                        match emulator_alias_address(sim) {
                            smix_simctl::registry::EmulatorAddress::At { serial }
                            | smix_simctl::registry::EmulatorAddress::MovedTo { serial, .. } => {
                                serial
                            }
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
                            smix_simctl::registry::EmulatorAddress::NotRunning { .. } => {
                                sim.udid.clone()
                            }
                            addr @ smix_simctl::registry::EmulatorAddress::NoIdentityRecorded {
                                ..
                            } => return Err(emulator_address_refusal(&device, sim, addr)),
                        }
                    } else {
                        resolve_device(&device)?
                    };
                    // an emulator starts by AVD name (written at registration);
                    // the serial is what answers once it is up
                    let kind = device_kind_of(&device);
                    let running =
                        kind == smix_simctl::registry::DeviceKind::Emulator && adb_knows(&udid);
                    if let Some(why) =
                        boot_cold::boot_refusal(&device, kind, running, cold, no_window || window)
                    {
                        return Err(CliError::Other(why));
                    }
                    let unlock_pin = boot_unlock::credential(&device, kind, unlock_pin)
                        .map_err(CliError::Other)?;
                    if kind == smix_simctl::registry::DeviceKind::Emulator {
                        let already = running;
                        let claim = boot_claim(if already {
                            EmulatorState::AlreadyRunning
                        } else {
                            EmulatorState::WasOff
                        });
                        if !already {
                            let book = load_registry().registry;
                            let at_port: Vec<(&str, &str)> = book
                                .all()
                                .filter(|(_, s)| s.udid.eq_ignore_ascii_case(&udid))
                                .filter_map(|(alias, s)| s.avd_name().map(|avd| (alias, avd)))
                                .collect();
                            let named = booting_emulator
                                .then(|| registered.as_ref().map(|s| s.avd_name()))
                                .flatten();
                            let avd = boot_avd::avd_to_start(&device, &udid, named, &at_port)
                                .map_err(CliError::Other)?;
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
                            started.map_err(|e| CliError::Other(format!("{e}")))?;
                            // recorded before the wait, which a Ctrl-C the emulator
                            // outlives may cut; withdrawn below if it never comes up
                            boot_record::record_emulator_boot(
                                &udid,
                                claim,
                                Some(smix_lease::Resource::Emulator {
                                    avd: avd.clone(),
                                    console_log: Some(console.display().to_string()),
                                }),
                            );
                            let ready = adb
                                .wait_for_boot(&udid, std::time::Duration::from_secs(180))
                                .await;
                            if let Err(e) = ready {
                                let stopped = match adb.stop_emulator(&udid).await {
                                    Ok(()) => {
                                        boot_record::withdraw_emulator_boot(&udid);
                                        "it has been stopped and the ledger no longer says \
                                         smix booted it"
                                            .to_string()
                                    }
                                    Err(stop) => format!(
                                        "stopping it failed ({stop}), so the ledger still \
                                         says smix booted it — `smix sim shutdown {udid}` \
                                         once it answers"
                                    ),
                                };
                                return Err(CliError::Other(format!(
                                    "{avd} was started and {udid} did not come up \
                                     within 180s: {e}\n\
                                     {stopped}. What the emulator printed is in {}",
                                    console.display()
                                )));
                            }
                        } else {
                            // found running: its name tells this ledger from the next AVD on the port
                            let identity = match smix_adb::AdbClient::new().avd_name(&udid).await {
                                Ok(avd) if !avd.is_empty() => {
                                    Some(smix_lease::Resource::Emulator {
                                        avd,
                                        console_log: None,
                                    })
                                }
                                _ => None,
                            };
                            boot_record::record_emulator_boot(&udid, claim, identity);
                        }
                        boot_unlock::leave_unlocked(&udid, unlock_pin.as_deref())
                            .await
                            .map_err(CliError::Other)?;
                        println!("booted: {udid}");
                        settings_cmd::defaults::apply_at_boot(&simctl, &device, &udid).await?;
                        return Ok(std::process::ExitCode::SUCCESS);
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
                    boot_record::boot_and_record(
                        &simctl,
                        &udid,
                        std::time::Duration::from_secs(120),
                    )
                    .await
                    .map_err(CliError::Other)?;
                    println!("booted: {udid}");
                    boot_record::enforce_registered_locale(&simctl, &device, &udid).await?;
                    settings_cmd::defaults::apply_at_boot(&simctl, &device, &udid).await?;
                }
                SimAction::Shutdown { device } => {
                    let udid = resolve_device(&device)?;
                    let emulator =
                        device_kind_of(&device) == smix_simctl::registry::DeviceKind::Emulator;
                    sim_shutdown::shutdown(&simctl, &udid, emulator).await?;
                }
                SimAction::Erase { device } => {
                    let udid = resolve_device(&device)?;
                    simctl.erase(&udid).await?;
                    println!("erased: {udid}");
                }
                SimAction::Budget(args) => {
                    budget_cmd::budget(args).await.map_err(CliError::Other)?;
                }
                SimAction::Repair { device } => {
                    let udid = resolve_device(&device)?;
                    return sim_repair::repair(&simctl, &udid).await;
                }
                SimAction::Posture { device, posture } => {
                    let udid = resolve_device(&device)?;
                    simctl.set_posture(&udid, posture).await?;
                    println!("posture: {udid} is {}", posture.name());
                }
                SimAction::Screenshot {
                    device,
                    out,
                    runner_port: port_flag,
                } => {
                    use smix_simctl::registry::DeviceKind;
                    let udid = resolve_device(&device)?;
                    // Sense is a flat capability: which tool takes the
                    // picture is smix's problem, not the caller's. What is
                    // not flat is a phone — its screen comes from the
                    // runner's XCUIScreen, and there is no device-tooling
                    // path to it at all. §9#1's third constraint says that
                    // has to be said out loud rather than degraded into an
                    // empty file that every later assertion measures.
                    let png = match device_kind_of(&device) {
                        DeviceKind::Simulator => simctl.screenshot(&udid).await?,
                        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => {
                            use smix_sdk::device_control::DeviceControl;
                            smix_sdk::android_device::AndroidDeviceControl::new()
                                .screenshot(&udid)
                                .await
                                .map_err(|e| CliError::Other(e.to_string()))?
                        }
                        DeviceKind::PhysicalIos => {
                            // Two routes, and the phone says which. Until
                            // Xcode 27 Apple exposed no screen capture for
                            // a phone through devicectl, and the runner's
                            // `XCUIScreen` was the only one — which needs
                            // the runner up. Xcode 27's devicectl has
                            // `capture screenshot`, and a phone that lists
                            // the capability is asked directly.
                            use smix_sdk::device_control::DeviceControl;
                            let phone = smix_sdk::devicectl_device::DevicectlClient::new(&udid);
                            let offers = phone
                                .offers(smix_sdk::devicectl_device::CAPABILITY_SCREENSHOT)
                                .await
                                .ok();
                            match phone_screenshot_route(offers) {
                                PhoneScreenshotRoute::Devicectl => phone
                                    .screenshot(&udid)
                                    .await
                                    .map_err(|e| CliError::Other(e.to_string()))?,
                                PhoneScreenshotRoute::Runner => {
                                    smix_capsule::runner::screenshot(act::runner_port(port_flag)?)
                                        .map_err(|e| CliError::Other(e.to_string()))?
                                }
                            }
                        }
                    };
                    if out.as_os_str() == "-" {
                        use std::io::Write;
                        std::io::stdout()
                            .write_all(&png)
                            .map_err(|e| CliError::Other(format!("write stdout: {e}")))?;
                    } else {
                        std::fs::write(&out, &png).map_err(|e| {
                            CliError::Other(format!("write {}: {e}", out.display()))
                        })?;
                        println!(
                            "screenshot: {udid} → {} ({} bytes)",
                            out.display(),
                            png.len()
                        );
                    }
                }
                SimAction::Launch {
                    device,
                    bundle_id,
                    child_env,
                    launch_args,
                } => {
                    sim_launch::run(&simctl, &device, &bundle_id, &child_env, &launch_args).await?
                }
                SimAction::Terminate(args) => terminate_cmd::run(args).await?,
                SimAction::Install { device, app_path } => {
                    let udid = resolve_device(&device)?;
                    let kind = device_kind_of(&device);
                    let control = device_control_for(kind, &udid);
                    // Who was in front before the payload lands.
                    //
                    // A reinstall ends the running copy of the app it
                    // replaces -- `adb install -r` always has -- and
                    // nothing said so. A consumer installed over the app
                    // they were driving, found the next step reading the
                    // launcher, and concluded the install had taken the
                    // runner down. The runner was fine; their app was
                    // gone. Read rather than assumed, and printed only
                    // when it really happened: a line every install
                    // carries is a line readers learn to skip.
                    let before = control.frontmost_app(&udid).await.ok().flatten();
                    control
                        .install(&udid, &app_path.display().to_string())
                        .await
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    println!("installed: {} on {udid}", app_path.display());
                    if let Some(was) = before {
                        let after = control.frontmost_app(&udid).await.ok().flatten();
                        if after.as_ref().map(|f| &f.package) != Some(&was.package) {
                            println!(
                                "  {} was running and this reinstall stopped it — \
                                 bring it back with `smix sim launch {device} {}`",
                                was.package, was.package
                            );
                        }
                    }
                }
                SimAction::Uninstall { device, bundle_id } => {
                    app_data_cmd::uninstall(&device, &bundle_id).await?
                }
                SimAction::ClearData(args) => app_data_cmd::clear(args).await?,
                SimAction::Reverse {
                    device,
                    port,
                    to,
                    remove,
                } => {
                    use smix_sdk::device_control::DeviceControl;
                    let serial = resolve_android_serial(&device)?;
                    let control = smix_sdk::android_device::AndroidDeviceControl::new();
                    let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
                    if remove {
                        control
                            .reverse_port_remove(&serial, port)
                            .await
                            .map_err(|e| CliError::Other(e.to_string()))?;
                        smix_lease::store::drop_reverse(&leases, &serial, port)
                            .map_err(|e| CliError::Other(e.to_string()))?;
                        println!("reverse: {serial} tcp:{port} closed");
                    } else {
                        // The device's own port is the default: a caller
                        // who wants them to differ says so.
                        let host_port = to.unwrap_or(port);
                        control
                            .reverse_port(&serial, port, host_port)
                            .await
                            .map_err(|e| CliError::Other(e.to_string()))?;
                        // Written after adb took it, never before. A row
                        // for a route that was never opened would have
                        // the next teardown close something that is not
                        // there, and report a clean device either way.
                        smix_lease::store::record_reverse(
                            &leases, &serial, &serial, port, host_port,
                        )
                        .map_err(|e| CliError::Other(e.to_string()))?;
                        println!(
                            "reverse: {serial} tcp:{port} -> 127.0.0.1:{host_port} \
                             (stays open until `smix sim reverse {device} {port} --remove`, \
                             or until the device goes away)"
                        );
                    }
                }
                SimAction::Wake { device } => lock_cmd::wake(&device).await?,
                SimAction::StayAwake { device, state } => {
                    lock_cmd::stay_awake(&device, state).await?
                }
                SimAction::Permission(args) => permission_cmd::run(&simctl, args).await?,
                SimAction::Lock(args) => lock_cmd::run(&simctl, args).await?,
                SimAction::Push(args) => return push_cmd::run(&simctl, args).await,
                SimAction::Notification(args) => notification_cmd::run(&simctl, args).await?,
                SimAction::Frontmost { device, json } => {
                    use smix_sdk::device_control::DeviceControl;
                    let serial = resolve_android_serial(&device)?;
                    let control = smix_sdk::android_device::AndroidDeviceControl::new();
                    let front = control
                        .frontmost_app(&serial)
                        .await
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    match (front, json) {
                        (Some(f), true) => println!(
                            "{}",
                            serde_json::json!({ "package": f.package, "activity": f.activity })
                        ),
                        (Some(f), false) => println!("frontmost: {} {}", f.package, f.activity),
                        // Nothing resumed is an answer — a lock screen,
                        // or a device still coming up — so it is said
                        // plainly rather than left to an empty line.
                        (None, true) => println!("null"),
                        (None, false) => {
                            println!("frontmost: nothing is resumed on {serial}");
                        }
                    }
                }
                SimAction::Crashes { device, app, json } => {
                    let kind = device_kind_of(&device);
                    let serial = match kind {
                        smix_simctl::registry::DeviceKind::Simulator => resolve_device(&device)?,
                        _ => resolve_android_serial(&device)?,
                    };
                    let all = device_control_for(kind, &serial)
                        .crash_reports(&serial)
                        .await
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    sim_crashes::print(&all, app.as_deref(), &serial, json)?;
                }
                SimAction::Openurl { device, url } => {
                    let udid = resolve_device(&device)?;
                    device_control_for(device_kind_of(&device), &udid)
                        .open_url(&udid, &url)
                        .await
                        .map_err(|e| CliError::Other(e.to_string()))?;
                    println!("opened: {url} on {udid}");
                }
                SimAction::Orientation(args) => orientation_cmd::run(&simctl, args).await?,
                SimAction::Appearance(args) => appearance_cmd::run(&simctl, args).await?,
                SimAction::Accessibility(args) => accessibility_cmd::run(&simctl, args).await?,
                SimAction::Settings(args) => settings_cmd::run(&simctl, args).await?,
                SimAction::Navigation(args) => navigation_cmd::run(args).await?,
                SimAction::Create(args) => sim_create::run(&simctl, args).await?,
                SimAction::Delete { device } => sim_delete::run(&simctl, &device).await?,
                SimAction::Log(args) => sim_log::run(args).await?,
                SimAction::Split(args) => sim_split::run(args).await?,
                SimAction::AllowDestructive { device } => {
                    let path = registry_path()?;
                    let allowed =
                        smix_simctl::registry::SimRegistry::allow_destructive(&path, &device);
                    host::forget();
                    match allowed {
                        Ok((alias, already)) => {
                            if already {
                                println!("{alias}: destructive actions were already allowed");
                            } else {
                                println!(
                                    "{alias}: destructive actions allowed — \
                                 erase / uninstall / keychain-reset will now run on it"
                                );
                            }
                        }
                        Err(e) => return Err(CliError::Other(e.to_string())),
                    }
                }
                SimAction::KeychainReset { device } => {
                    let udid = resolve_device(&device)?;
                    let control = smix_sdk::ios_device::IosDeviceControl::new();
                    with_device_lease(&control, &udid, |leased| async move {
                        leased.keychain_reset().await?;
                        Ok(((), leased))
                    })
                    .await?;
                    println!("keychain reset: {udid}");
                }
                SimAction::Locale(args) => locale_cmd::run(&simctl, args).await?,
                SimAction::Keyboard(args) => keyboard_cmd::run(&simctl, args).await?,
                SimAction::Exec { device, verb, args } => {
                    return cmd_sim_exec(&device, &verb, &args).await;
                }
            }
        }
        Cmd::Runner { action } => {
            let root = smix_workspace_root()?;
            match action {
                RunnerAction::Up {
                    device,
                    device_flag,
                    platform,
                    bundle,
                    runner_project,
                    runner_port: port_flag,
                    supervise,
                    team,
                    no_launch,
                    force,
                    take_over,
                } => {
                    // clap has refused neither and both
                    let device = device
                        .or(device_flag)
                        .expect("clap requires one of the two forms");
                    let platform = crate::platform::runner_up_platform(
                        platform,
                        lookup_registered(&device).map(|s| s.kind),
                    );
                    if platform == RunPlatform::Android {
                        reject_ios_only_up_flags(runner_project.is_some(), supervise)
                            .map_err(CliError::Other)?;
                        let port = port_flag
                            .or_else(|| lookup_registered(&device).and_then(|s| s.runner_port))
                            .unwrap_or(smix_capsule::runner_android::DEFAULT_ANDROID_PORT);
                        // The adb serial is the device id, but it still
                        // has to be a device smix was invited to touch:
                        // this installs an APK.
                        let serial = resolve_android_serial(&device)?;
                        let opts = smix_capsule::runner_android::UpOptions {
                            timeout_secs: smix_capsule::runner::up_timeout_secs(
                                smix_capsule::runner::ANDROID_UP_TIMEOUT_SECS,
                            )
                            .map_err(CliError::Other)?,
                            force,
                            take_over,
                            app: bundle,
                            relaunch: !no_launch,
                        };
                        smix_capsule::runner_android::up_with_options(&root, &serial, port, &opts)
                            .map_err(CliError::Other)?;
                        return Ok(std::process::ExitCode::SUCCESS);
                    }
                    // port: --runner-port / SMIX_RUNNER_PORT, the registered port, 22087
                    let sims_port = lookup_registered(&device).and_then(|s| s.runner_port);
                    let port = port_flag
                        .or(sims_port)
                        .unwrap_or(smix_runner_wire::DEFAULT_IOS_RUNNER_PORT);
                    let udid = resolve_device(&device)?;
                    // a physical device needs a signing team and another
                    // destination; the registry says which, never the id's shape
                    let physical_team = match lookup_registered(&device) {
                        Some(sim) if sim.kind.is_physical() => {
                            let facts = smix_capsule::signing::collect_facts(&udid);
                            Some(
                                smix_capsule::signing::resolve_team(team.as_deref(), &facts)
                                    .map_err(|e| CliError::Other(e.to_string()))?,
                            )
                        }
                        _ => None,
                    };
                    // Bare `smix runner up` defaults to record_enabled=false;
                    // the capsule path (`capsule::up`) overrides to true
                    // via TEST_RUNNER_SMIX_RECORD_ENABLED=1.
                    let target = match physical_team.as_deref() {
                        Some(team) => smix_capsule::runner::RunnerTarget::Physical { team },
                        None => smix_capsule::runner::RunnerTarget::Simulator,
                    };
                    // Turn the simulator on here, and write down that we
                    // did. It came up either way — `xcodebuild test
                    // -destination platform=iOS Simulator,id=…` boots it
                    // as a side effect — but then nothing on the machine
                    // could say who turned it on, and `lease owner` exits
                    // 3 for a device that is very much running. That code
                    // is what `pick-dev-sim` reads, so a good simulator
                    // looked busy and the 4.1.0 ship failed on it.
                    //
                    // §9 #9: who booted a device is a fact about the
                    // machine. Letting a subprocess create that fact
                    // without recording it is the same as not having it.
                    if physical_team.is_none() {
                        let simctl = SimctlClient::new();
                        // the same room a `sim boot` needs; a device already up needs none
                        budget::check_boot(&udid, 0).await.map_err(|e| {
                            CliError::Other(format!(
                                "{e}\n  or boot it first, waiting for room: smix sim boot {udid} --wait <seconds>"
                            ))
                        })?;
                        let claim = boot_record::boot_and_record(
                            &simctl,
                            &udid,
                            std::time::Duration::from_secs(120),
                        )
                        .await
                        .map_err(CliError::Other)?;
                        if claim == BootClaim::ClaimAsOurs {
                            settings_cmd::defaults::apply_at_boot(&simctl, &udid, &udid).await?;
                        }
                    }
                    smix_capsule::runner::up_on(
                        &root,
                        &udid,
                        port,
                        bundle.as_deref(),
                        runner_project.as_deref(),
                        smix_capsule::runner::UpOptions {
                            supervise,
                            attach_without_relaunch: no_launch,
                            force_recover: force,
                            ..Default::default()
                        },
                        target,
                    )
                    .map_err(CliError::Other)?;
                }
                RunnerAction::Forward { device, port } => {
                    let udid = resolve_device(&device)?;
                    let Some(found) = smix_usbmux::find_by_serial(&udid)
                        .map_err(|e| CliError::Other(e.to_string()))?
                    else {
                        return Err(CliError::Other(format!(
                            "usbmux does not see device {udid}. It is the transport smix \
                             drives through, so its view is the one that counts — a device \
                             `devicectl` calls available can still be off the USB bus.\n\
                             Check the cable, then `smix sim list`."
                        )));
                    };
                    let forward = smix_usbmux::forward(found.device_id, port, port)
                        .map_err(|e| CliError::Other(format!("bind 127.0.0.1:{port}: {e}")))?;
                    println!(
                        "forwarding 127.0.0.1:{} -> {udid}:{port}",
                        forward.local_port()
                    );
                    // Hold it open. The forwarder lives for as long as
                    // this process does, which is the whole reason this
                    // subcommand exists — a listener in the `runner up`
                    // process would die with it.
                    loop {
                        std::thread::sleep(std::time::Duration::from_secs(3600));
                    }
                }
                RunnerAction::Uninstall { platform, device } => {
                    if platform != RunPlatform::Android {
                        return Err(CliError::Other(
                            "runner uninstall is Android-only: the iOS runner is launched by \
                             xcodebuild and installs no standalone package"
                                .to_string(),
                        ));
                    }
                    let serial = resolve_android_serial(&device)?;
                    smix_capsule::runner_android::uninstall(&serial).map_err(CliError::Other)?;
                }
                RunnerAction::Down {
                    platform,
                    device_pos,
                    device,
                    include_unrecorded,
                    take_over,
                    runner_port,
                } => runner_down::run(
                    platform,
                    device_pos.or(device),
                    include_unrecorded,
                    take_over,
                    runner_port,
                )?,
                RunnerAction::Cycle {
                    platform,
                    runner_project,
                    runner_port: port_flag,
                } => {
                    // The platform is a flag here, the same shape as
                    // `down` and `up`, rather than a second notation
                    // invented for this verb.
                    //
                    // It used to take neither platform nor device,
                    // dispatch straight into the iOS path, and read
                    // iOS's state.json — so typed against an Android
                    // runner it went looking in another platform's
                    // records, found nothing, and answered "no runner
                    // recorded". A consumer reported that sentence as a
                    // state problem, because that is what it reads as.
                    // The verb had never worked there: `fn cycle` does
                    // not exist in the Android runner at all.
                    //
                    // §9 #1 (iii): a capability that is not available is
                    // a loud error, never a quiet wrong answer.
                    if platform == RunPlatform::Android {
                        return Err(CliError::Other(
                            "runner cycle has no Android path. Cycling restarts the \
                             xcodebuild test host, and the Android runner is an \
                             instrumentation with no counterpart to restart. Use \
                             `smix runner down --platform android --device <serial>` \
                             then `smix runner up --platform android --device \
                             <serial>`. Until 6.6 this read iOS's records and told \
                             you no runner was recorded."
                                .to_string(),
                        ));
                    }
                    let port = act::runner_port(port_flag)?;
                    smix_capsule::runner::cycle(&root, port, runner_project.as_deref())
                        .map_err(CliError::Other)?;
                }
                RunnerAction::Supervise {
                    runner_project,
                    runner_port: port,
                } => {
                    let port = act::runner_port(port)?;
                    smix_capsule::runner::supervise(&root, port, runner_project.as_deref())
                        .map_err(CliError::Other)?;
                }
                RunnerAction::List { prune } => {
                    let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
                    return Ok(std::process::ExitCode::from(runner_list::run(
                        &leases, prune,
                    )?));
                }
                RunnerAction::ListSessions { runner_port: port } => {
                    let port = act::runner_port(port)?;
                    let client = smix_runner_client::HttpRunnerClient::new(port);
                    // `run` is already on the process runtime; a second
                    // runtime here panics with "Cannot start a runtime
                    // from within a runtime" on every call.
                    let resp = client
                        .list_sessions()
                        .await
                        .map_err(|e| CliError::Other(format!("/session/list: {e}")))?;
                    if resp.sessions.is_empty() {
                        println!("(no open sessions)");
                    } else {
                        println!(
                            "{:<38} {:<40} openedAtMs        lastActivatedAtMs",
                            "sessionId", "bundleId"
                        );
                        for s in &resp.sessions {
                            println!(
                                "{:<38} {:<40} {:<17} {}",
                                s.session_id, s.bundle_id, s.opened_at_ms, s.last_activated_at_ms,
                            );
                        }
                    }
                }
                RunnerAction::Install { path, force } => {
                    if let Some(target) = path {
                        runner_install_into(&target, force)?;
                    } else {
                        runner_install_default(force)?;
                    }
                }
            }
        }
        Cmd::Down { runner_port: port } => {
            let root = smix_workspace_root()?;
            down::run(&root, act::runner_port(port)?)
                .await
                .map_err(CliError::Other)?;
        }
        Cmd::Guard {
            action: fence::GuardAction::Lifecycle,
        } => return Ok(std::process::ExitCode::from(fence::guard_lifecycle()?)),
        Cmd::Lease { action } => {
            let code = match scope_lease::run(action).await? {
                Ok(code) => code,
                Err(action) => {
                    let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
                    lease_cmd::run(&leases, action).await?
                }
            };
            return Ok(std::process::ExitCode::from(code));
        }
        Cmd::Record { action } => {
            record_cmd::run(action).await?;
        }
        Cmd::Capsule { action } => {
            let root = smix_workspace_root()?;
            let port = match &action {
                CapsuleAction::Up { runner_port: p, .. }
                | CapsuleAction::Down { runner_port: p, .. } => act::runner_port(*p)?,
            };
            let capture_endpoint = std::env::var("SMIX_CAPTURE_ENDPOINT")
                .unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
            match action {
                CapsuleAction::Up {
                    device,
                    bundle,
                    soft,
                    require_hard,
                    no_capture,
                    no_launch,
                    ..
                } => {
                    let udid = resolve_device(&device)?;
                    capsule::capsule_supports(device_kind_of(&device), &device)
                        .map_err(CliError::Other)?;
                    capsule::up(capsule::UpOptions {
                        root: &root,
                        udid: &udid,
                        runner_port: port,
                        capture_endpoint: &capture_endpoint,
                        bundle: Some(&bundle),
                        soft,
                        require_hard,
                        no_capture,
                        no_launch,
                    })
                    .await
                    .map_err(CliError::Other)?;
                }
                CapsuleAction::Down { device, .. } => {
                    let udid = resolve_device(&device)?;
                    capsule::capsule_supports(device_kind_of(&device), &device)
                        .map_err(CliError::Other)?;
                    capsule::down(&root, &udid).await.map_err(CliError::Other)?;
                }
            }
        }
        Cmd::Tap(TapArgs {
            selector,
            ocr_locale,
            port,
            device,
            platform,
            then_screenshot,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            match then_screenshot {
                Some(out) => act::cmd_tap_then_screenshot(selector, p, plat, &out)
                    .await
                    .map_err(|e| CliError::Other(e.to_string()))?,
                None => act::cmd_tap(selector, p, plat, ocr_locale)
                    .await
                    .map_err(|e| CliError::Other(e.to_string()))?,
            }
        }
        Cmd::Find(FindArgs {
            selector,
            ocr_locale,
            port,
            device,
            platform,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            act::cmd_find(selector, p, plat, ocr_locale)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::WaitFor(WaitForArgs {
            selector,
            ocr_locale,
            timeout,
            port,
            device,
            platform,
            absent,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            act::cmd_wait_for(selector, timeout, p, plat, absent, ocr_locale)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Fill(FillArgs {
            selector,
            text,
            text_env,
            set_text,
            port,
            device,
            platform,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            let text = fill_secret::text_to_type(text, text_env).map_err(CliError::Other)?;
            act::cmd_fill(selector, text, p, plat, set_text)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::PressKey(PressKeyArgs {
            key,
            port,
            device,
            platform,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            act::cmd_press_key(key, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Scroll(ScrollArgs {
            selector,
            direction,
            port,
            device,
            platform,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            act::cmd_scroll(selector, direction, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Pinch(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            pinch_cmd::cmd_pinch(args, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::RotateCrown(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            crown_cmd::cmd_rotate_crown(args, p, plat)
                .await
                .map_err(CliError::Other)?;
        }
        Cmd::LongPress(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            drag_cmd::cmd_long_press(args, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Drag(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            drag_cmd::cmd_drag(args, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Hover(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            hover_cmd::cmd_hover(args, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::WindowSize(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            window_cmd::cmd_window_size(args, p, plat)
                .await
                .map_err(CliError::Other)?;
        }
        Cmd::Swipe(args) => {
            let (p, plat) = runner_dial_target(args.port, args.device.as_deref(), args.platform)?;
            swipe_cmd::cmd_swipe(args, p, plat)
                .await
                .map_err(CliError::Other)?;
        }
        Cmd::HideKeyboard(t) => {
            let (p, plat) = runner_dial_target(t.port, t.device.as_deref(), t.platform)?;
            act::cmd_hide_keyboard(p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Tree(TreeArgs {
            json,
            port,
            device,
            platform,
            keyboard,
            reader,
        }) => {
            let p = runner_dial_port(port, device.as_deref())?;
            // Only for the caveat, which is about Android: shown only when the
            // device is known to be one, never for a platform not told.
            let ios = !runner_dial_target(port, device.as_deref(), platform)
                .is_ok_and(|(_, plat)| plat == smix_driver::Platform::Android);
            act::cmd_tree(json, p, keyboard, reader.to_act(), ios, device.as_deref())
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Describe(args) => {
            let p = runner_dial_port(args.port, args.device.as_deref())?;
            describe_cmd::cmd_describe(args.json, args.compact, p)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::SystemPopups { json, port, device } => {
            let p = runner_dial_port(port, device.as_deref())?;
            act::cmd_system_popups(json, p)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::SystemPopupAction {
            popup_id,
            button_id,
            port,
            device,
        } => {
            let p = runner_dial_port(port, device.as_deref())?;
            act::cmd_system_popup_action(&popup_id, &button_id, p)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::RunScript(RunScriptArgs {
            path,
            port,
            device,
            platform,
        }) => {
            let (p, plat) = runner_dial_target(port, device.as_deref(), platform)?;
            script::cmd_run_script(&path, p, plat)
                .await
                .map_err(|e| CliError::Other(e.to_string()))?;
        }
        Cmd::Run(RunArgs {
            flows,
            device,
            also_device,
            parallel,
            nodes,
            bundle_id,
            animations,
            runner_port,
            no_launch,
            platform,
            apps_config,
            env,
            debug_output,
            verbose,
            format,
            activate,
            fail_fast,
            retry,
            await_signal,
            gate_signal,
            gate_signal_timeout_ms,
            expect_log_clean,
            metro_log_url,
            log_sources,
            fixture_registry,
            force_key_events,
            settle_max_ms,
            settle_frames,
            give_up_when_still_ms,
            no_fail_annotate,
            check,
        }) => {
            let settle = settle_from_flags(settle_max_ms, settle_frames);
            // v2 break #3: resolve the four behavior switches once, here
            // at the CLI edge. Priority: `.smix/config.yaml switches.*` >
            // `SMIX_*` env > default(false). This resolver is the ONLY
            // place these four env names carry weight on the `smix run` /
            // `--check` path; reading one (env source) earns a named
            // deprecation warn. The resolved values are injected into the
            // parser (via FlowArgs → thread-local override) and the sdk
            // (via FlowArgs → App builder) — parser/sdk keep their own env
            // reads solely as the non-CLI fallback.
            let switches = smix_capsule::runner::load_switches();
            let sw_auto_ocr = smix_capsule::runner::resolve_switch(
                switches.auto_ocr_fallback,
                "SMIX_AUTO_OCR_FALLBACK",
            );
            let sw_ai_assertions = smix_capsule::runner::resolve_switch(
                switches.enable_ai_assertions,
                "SMIX_ENABLE_AI_ASSERTIONS",
            );
            let sw_assert_no_autorecord = smix_capsule::runner::resolve_switch(
                switches.assert_screenshot_no_autorecord,
                "SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD",
            );
            let sw_launch_reinstall = smix_capsule::runner::resolve_switch(
                switches.launch_fresh_force_reinstall,
                "SMIX_LAUNCH_FRESH_FORCE_REINSTALL",
            );
            let warn_if_env = |r: &smix_capsule::runner::ResolvedSwitch,
                               env_name: &str,
                               key: &str| {
                if r.source == smix_capsule::runner::SwitchSource::Env {
                    eprintln!(
                        "warning: {env_name} is deprecated; use .smix/config.yaml switches.{key}"
                    );
                }
            };
            if check {
                // `--check` only parses, so only the two parse-time
                // switches matter here. Warn for those, then pin them on
                // the parser override seam right before parse_flow_yaml —
                // synchronous, no tokio, so no thread-migration concern.
                warn_if_env(&sw_auto_ocr, "SMIX_AUTO_OCR_FALLBACK", "autoOcrFallback");
                warn_if_env(
                    &sw_ai_assertions,
                    "SMIX_ENABLE_AI_ASSERTIONS",
                    "enableAiAssertions",
                );
                smix_adapter_maestro::set_auto_ocr_fallback_override(Some(sw_auto_ocr.value));
                smix_adapter_maestro::set_ai_assertions_override(Some(sw_ai_assertions.value));
                // Invoked via either `--check` or its `--dry-run`
                // alias; render prefix neutrally so the output reads
                // correctly for both.
                let mut fail = 0u8;
                let mut step_total: usize = 0;
                for flow_path in &flows {
                    match std::fs::read_to_string(flow_path) {
                        Ok(yaml) => match smix_adapter_maestro::parse_flow_yaml(&yaml) {
                            Ok(flow) => {
                                let n = flow.steps.len();
                                step_total += n;
                                eprintln!(
                                    "smix run: parse OK  {} ({n} step{})",
                                    flow_path.display(),
                                    if n == 1 { "" } else { "s" },
                                );
                            }
                            Err(e) => {
                                eprintln!("smix run: parse FAIL {}: {e}", flow_path.display());
                                fail = 2;
                            }
                        },
                        Err(e) => {
                            eprintln!("smix run: parse FAIL {}: read: {e}", flow_path.display());
                            fail = 2;
                        }
                    }
                }
                if fail == 0 {
                    eprintln!(
                        "smix run: parse OK — {} flow{}, {step_total} total step{}",
                        flows.len(),
                        if flows.len() == 1 { "" } else { "s" },
                        if step_total == 1 { "" } else { "s" },
                    );
                }
                return Ok(std::process::ExitCode::from(fail));
            }

            // Federation lane: shard the flows across the nodes in a
            // roster yaml. Devices come from the roster (`--nodes`
            // conflicts with `--device`/`--also-device`/`--parallel`),
            // the leaves run remotely under `--format json`, and the
            // merged report is one JSON document on stdout — exit is
            // the worst of nodes. Sync/rebuild never happen here: the
            // readiness gate only judges (repair is the sync script's
            // job), and a red gate fast-fails before anything fans out.
            if let Some(nodes_path) = &nodes {
                let yaml = std::fs::read_to_string(nodes_path)
                    .map_err(|e| CliError::Other(format!("read {}: {e}", nodes_path.display())))?;
                let node_specs =
                    federation::parse_nodes(&yaml).map_err(|e| CliError::Other(e.to_string()))?;
                // Flow paths are repo-relative and must exist on every
                // node at the same path; the scheduler repo is the
                // authority, so a flow missing here fails fast before
                // any ssh is dialed.
                for flow in &flows {
                    if !flow.is_file() {
                        return Err(CliError::Other(format!(
                            "flow not found locally: {} — flow paths are repo-relative \
                             and must exist on every node (scheduler repo is the authority)",
                            flow.display()
                        )));
                    }
                }
                // Same CLI-sourced passthrough set as the parallel lane,
                // except `--debug-output`: the remote leaves stage their
                // artifacts under the fixed per-repo dir and the user's
                // directory is the local rsync-pull target instead.
                // Every token is shell-quoted — passthrough rides the
                // remote command string verbatim.
                let mut passthrough: Vec<String> = Vec::new();
                if let Some(b) = &bundle_id {
                    passthrough.push("--bundle-id".into());
                    passthrough.push(b.clone());
                }
                if no_launch {
                    passthrough.push("--no-launch".into());
                }
                if animations {
                    passthrough.push("--animations".into());
                }
                if activate {
                    passthrough.push("--activate".into());
                }
                if verbose {
                    passthrough.push("--verbose".into());
                }
                if fail_fast {
                    passthrough.push("--fail-fast".into());
                }
                if retry != 1 {
                    passthrough.push("--retry".into());
                    passthrough.push(retry.to_string());
                }
                // Forward --platform only when it was given. Left out,
                // each node reads it from its own --device, the same way
                // the single-machine path does — forwarding a guessed
                // default would override that inference downstream.
                if let Some(p) = platform {
                    passthrough.push("--platform".into());
                    passthrough.push(
                        match p {
                            RunPlatform::Ios => "ios",
                            RunPlatform::Android => "android",
                        }
                        .into(),
                    );
                }
                if let Some(a) = &apps_config {
                    passthrough.push("--apps-config".into());
                    passthrough.push(a.display().to_string());
                }
                if debug_output.is_some() {
                    passthrough.push("--debug-output".into());
                    passthrough.push(federation::FED_ARTIFACT_DIR.into());
                }
                for (k, v) in &env {
                    passthrough.push("--env".into());
                    passthrough.push(format!("{k}={v}"));
                }
                let passthrough: Vec<String> = passthrough
                    .iter()
                    .map(|t| federation::shell_quote(t))
                    .collect();
                let flow_strs: Vec<String> =
                    flows.iter().map(|p| p.display().to_string()).collect();
                let slots = federation::expand_slots(&node_specs);
                let assignments = federation::assign_flows(flow_strs.len(), &slots);
                let merged = federation::run_federation(
                    &node_specs,
                    &assignments,
                    &flow_strs,
                    &passthrough,
                    debug_output.as_deref(),
                )
                .map_err(|e| CliError::Other(e.to_string()))?;
                let doc = serde_json::to_string(&merged)
                    .map_err(|e| CliError::Other(format!("serialize merged report: {e}")))?;
                println!("{doc}");
                return Ok(std::process::ExitCode::from(merged.aggregate_exit));
            }

            // Parallel multi-sim. Shard the flows across `--device` +
            // `--also-device`, each shard a child `smix run` pinned to
            // one sim — so a shard reuses the sequential single-sim path
            // verbatim rather than re-implementing it concurrently. Only
            // when >1 sim is actually in play; `--parallel 1` (default)
            // or a single device falls through to the path below,
            // byte-identical.
            let all_devices: Vec<String> = device
                .iter()
                .cloned()
                .chain(also_device.iter().cloned())
                .collect();
            let sim_count = parallel::effective_sim_count(parallel, all_devices.len());
            if sim_count > 1 {
                let devices = &all_devices[..sim_count];
                let flow_strs: Vec<String> =
                    flows.iter().map(|p| p.display().to_string()).collect();
                let buckets = parallel::shard_flows(flow_strs.len(), sim_count);
                let shards: Vec<(String, Vec<String>)> = buckets
                    .iter()
                    .enumerate()
                    .map(|(i, idxs)| {
                        (
                            devices[i].clone(),
                            idxs.iter().map(|&j| flow_strs[j].clone()).collect(),
                        )
                    })
                    .collect();
                // CLI-sourced flags a child needs; behaviour switches and
                // the flow's own appId are inherited via config/env and
                // yaml. runner_port is per-sim (skipped → each child
                // resolves its own); await/gate signals are batch
                // coordination, not per-shard; --parallel/--also-device
                // never recurse.
                let mut passthrough: Vec<String> = Vec::new();
                if let Some(b) = &bundle_id {
                    passthrough.push("--bundle-id".into());
                    passthrough.push(b.clone());
                }
                if no_launch {
                    passthrough.push("--no-launch".into());
                }
                if animations {
                    passthrough.push("--animations".into());
                }
                if activate {
                    passthrough.push("--activate".into());
                }
                if verbose {
                    passthrough.push("--verbose".into());
                }
                if fail_fast {
                    passthrough.push("--fail-fast".into());
                }
                if retry != 1 {
                    passthrough.push("--retry".into());
                    passthrough.push(retry.to_string());
                }
                // Forward --platform only when it was given. Left out,
                // each node reads it from its own --device, the same way
                // the single-machine path does — forwarding a guessed
                // default would override that inference downstream.
                if let Some(p) = platform {
                    passthrough.push("--platform".into());
                    passthrough.push(
                        match p {
                            RunPlatform::Ios => "ios",
                            RunPlatform::Android => "android",
                        }
                        .into(),
                    );
                }
                if let Some(a) = &apps_config {
                    passthrough.push("--apps-config".into());
                    passthrough.push(a.display().to_string());
                }
                if let Some(d) = &debug_output {
                    passthrough.push("--debug-output".into());
                    passthrough.push(d.display().to_string());
                }
                for (k, v) in &env {
                    passthrough.push("--env".into());
                    passthrough.push(format!("{k}={v}"));
                }
                let exe = std::env::current_exe()
                    .map_err(|e| CliError::Other(format!("cannot find smix binary: {e}")))?;
                let code = parallel::run_parallel(&exe, &shards, &passthrough);
                return Ok(std::process::ExitCode::from(code));
            }

            // The verbose flag sets SMIX_LOG=debug for this process
            // only. tracing_subscriber (initialized in whichever binary
            // set it up) will pick it up.
            if verbose && std::env::var_os("SMIX_LOG").is_none() {
                // SAFETY: process is single-threaded here (before any
                // adapter/sdk async setup). setting env is safe.
                unsafe { std::env::set_var("SMIX_LOG", "debug") };
            }
            // No --device: fall back to this project's default device —
            // the pointer `smix init` recorded, keyed by the project path,
            // in the machine store. Explicit --device wins; with no pointer
            // the old behaviour stands. Never "whatever is attached" — only
            // a device the project deliberately registered.
            let device = run_device::run_device_ref(device.as_deref(), || {
                let path = registry_path().map_err(|e| e.to_string());
                run_device::project_pointer(path, &project_key())
            })
            .map_err(CliError::Other)?;
            let udid = run_device::run_udid(device.as_deref(), |d| {
                resolve_device(d).map_err(|e| e.to_string())
            })
            .map_err(CliError::Other)?;
            fence::refuse_if_outside(udid.as_deref()).await?;
            // Announce the run before it starts, and hold the device for
            // as long as this command lasts — every flow, every retry.
            // Released when this binding goes out of scope.
            let _run_lease = hold_run_lease(udid.as_deref())?;
            // No placeholder default: run_flow resolves the app from the
            // flow's own appId when the flag is absent. The literal
            // com.example.app default here once made the quickstart form
            // undriveable. `attribution_bundle` below is best-effort for
            // .ips crash attribution only.
            let bundle = bundle_id.clone();
            // flag/env → the device's live runner → its registered
            // runnerPort → its platform's default
            let port = run_device::run_port(runner_port, || {
                device
                    .as_deref()
                    .map_or(Ok(None), runner_target::device_port)
            })
            .map_err(CliError::Other)?;
            // Read the platform from the device rather than an argument
            // that defaulted to iOS. A run with no --device has no kind
            // to read and keeps the old default; a --device the registry
            // classifies decides; a --device it cannot classify, with no
            // --platform, is an error rather than a silent iOS guess —
            // which is what sent an Android launchApp to simctl.
            let plat = match device.as_deref() {
                None => platform.unwrap_or(RunPlatform::Ios),
                Some(d) => {
                    match resolve_run_platform(platform, runner_target::known_device_kind(d)) {
                        Ok(p) => p,
                        Err(e) => return Err(CliError::Other(e)),
                    }
                }
            }
            .to_flow();
            let out_fmt = format.to_adapter();
            // The run path consumes all four switches. Warn once for any
            // sourced from a deprecated env var, then inject Some(value)
            // into every flow's FlowArgs below.
            warn_if_env(&sw_auto_ocr, "SMIX_AUTO_OCR_FALLBACK", "autoOcrFallback");
            warn_if_env(
                &sw_ai_assertions,
                "SMIX_ENABLE_AI_ASSERTIONS",
                "enableAiAssertions",
            );
            warn_if_env(
                &sw_assert_no_autorecord,
                "SMIX_ASSERT_SCREENSHOT_NO_AUTORECORD",
                "assertScreenshotNoAutorecord",
            );
            warn_if_env(
                &sw_launch_reinstall,
                "SMIX_LAUNCH_FRESH_FORCE_REINSTALL",
                "launchFreshForceReinstall",
            );

            // Batch invocation. When N flows are listed, iterate;
            // exit = max(per-flow codes). Per-flow debug-output subdir
            // keyed by flow basename.
            let multi_flow = flows.len() > 1;
            let mut worst_exit: u8 = 0;
            // With `--format junit`, each flow's last attempt, printed as
            // one document once every flow has run.
            let mut junit_suites: Vec<String> = Vec::new();
            for (idx, flow_path) in flows.iter().enumerate() {
                // Per-flow debug-output subdir when running multiple
                // flows. Single-flow batches keep the raw dir for
                // backwards byte-compat.
                let per_flow_debug = debug_output.as_ref().map(|d| {
                    if multi_flow {
                        let stem = flow_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("flow")
                            .to_string();
                        d.join(stem)
                    } else {
                        d.clone()
                    }
                });
                if multi_flow {
                    eprintln!(
                        "smix run: [{}/{}] {}",
                        idx + 1,
                        flows.len(),
                        flow_path.display()
                    );
                }
                // Per-flow retry loop + attempt attribution.
                // Retry only fires on non-zero exit. Each attempt records
                // status + errorClass (best-effort from exit code) + wallMs
                // + any new `.ips` for the target bundle appearing between
                // attempt start and end. `flow-attempts.json` persistence
                // + `smix diagnostic dump` overlay surface the attribution
                // table.
                let attribution_bundle: Option<String> = bundle.clone().or_else(|| {
                    smix_adapter_maestro::parse_flow_file(flow_path)
                        .ok()
                        .map(|f| f.app_id)
                        .filter(|a| !a.is_empty())
                });
                let max_attempts = retry.max(1);
                let mut attempts: Vec<smix_runner_wire::FlowAttempt> = Vec::new();
                let flow_name = flow_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| flow_path.display().to_string());
                let mut final_code: u8 = 1;
                let mut final_suite: Option<String> = None;
                for attempt_index in 0..max_attempts {
                    if attempt_index > 0 {
                        eprintln!("smix run: retry #{attempt_index} for flow {flow_name}");
                    }
                    let ips_before = ips_snapshot(attribution_bundle.as_deref());
                    let started = std::time::Instant::now();
                    let outcome =
                        smix_adapter_maestro::run_flow_outcome(smix_adapter_maestro::FlowArgs {
                            flow: flow_path.clone(),
                            udid: udid.clone(),
                            bundle_id: bundle.clone(),
                            runner_port: port,
                            animations,
                            no_launch,
                            platform: plat,
                            apps_config: apps_config.clone(),
                            env_vars: env.clone(),
                            debug_output: per_flow_debug.clone(),
                            verbose,
                            format: out_fmt,
                            auto_activate: activate,
                            metro_log_url: metro_log_url.clone(),
                            app_log: log_sources.app_log,
                            log_files: log_sources.log_files.clone(),
                            await_signal: await_signal.clone(),
                            gate_signal: gate_signal.clone(),
                            gate_signal_timeout_ms,
                            expect_log_clean,
                            fixture_registry: fixture_registry.clone(),
                            force_key_events,
                            settle,
                            give_up_when_still: give_up_when_still_ms
                                .map(std::time::Duration::from_millis),
                            no_fail_annotate,
                            auto_ocr_fallback: Some(sw_auto_ocr.value),
                            ai_assertions: Some(sw_ai_assertions.value),
                            assert_screenshot_no_autorecord: Some(sw_assert_no_autorecord.value),
                            launch_fresh_force_reinstall: Some(sw_launch_reinstall.value),
                        })
                        .await;
                    let code = outcome.code;
                    final_suite = outcome.junit;
                    let wall_ms = started.elapsed().as_millis() as u64;
                    let ips_after = ips_snapshot(attribution_bundle.as_deref());
                    let new_ips: Option<String> =
                        ips_after.iter().find(|p| !ips_before.contains(*p)).cloned();
                    // The adapter's real exit-code table (entry.rs
                    // run_error_to_exit): 2 parse, 3 expectation/SDK,
                    // 4 unknown verb, 5 cycle/IO, 6 unreachable. The old
                    // mapping here invented 1=expectation and 2=timeout,
                    // so parse errors were attributed as timeouts and
                    // real expectation failures as bare EXIT_3.
                    let (status, error_class) = match code {
                        0 => ("ok".to_string(), None),
                        2 => ("error".to_string(), Some("PARSE_ERROR".to_string())),
                        3 => ("error".to_string(), Some("EXPECTATION_FAILURE".to_string())),
                        4 => ("error".to_string(), Some("UNKNOWN_VERB".to_string())),
                        5 => ("error".to_string(), Some("FLOW_IO_ERROR".to_string())),
                        6 => ("error".to_string(), Some("RUNNER_UNREACHABLE".to_string())),
                        130 | 143 => ("interrupted".to_string(), Some("SIGNAL".to_string())),
                        n => ("error".to_string(), Some(format!("EXIT_{n}"))),
                    };
                    let mut a = smix_runner_wire::FlowAttempt::default();
                    a.attempt_index = attempt_index;
                    a.status = status;
                    a.error_class = error_class;
                    a.ips_generated = new_ips;
                    a.wall_ms = wall_ms;
                    attempts.push(a);
                    final_code = code;
                    if code == 0 {
                        break;
                    }
                }
                // Persist per-flow attempts so `smix diagnostic dump`
                // (later, separate process) can render the attribution.
                // Wire type doesn't implement the trait; convert to local
                // shape here (thin adapter).
                struct AttemptView<'a>(&'a smix_runner_wire::FlowAttempt);
                impl<'a> smix_simctl::FlowAttemptShape for AttemptView<'a> {
                    fn attempt_index(&self) -> u32 {
                        self.0.attempt_index
                    }
                    fn status(&self) -> &str {
                        &self.0.status
                    }
                    fn error_class(&self) -> Option<&str> {
                        self.0.error_class.as_deref()
                    }
                    fn ips_generated(&self) -> Option<&str> {
                        self.0.ips_generated.as_deref()
                    }
                    fn wall_ms(&self) -> u64 {
                        self.0.wall_ms
                    }
                }
                let views: Vec<AttemptView> = attempts.iter().map(AttemptView).collect();
                smix_simctl::record_flow_attempts(&flow_name, &views);
                worst_exit = worst_exit.max(final_code);
                junit_suites.extend(final_suite);
                if fail_fast && final_code != 0 {
                    eprintln!(
                        "smix run: --fail-fast — aborting batch on first failure (exit={final_code})"
                    );
                    break;
                }
            }
            if !junit_suites.is_empty() {
                println!("{}", smix_adapter_maestro::junit_document(&junit_suites));
            }
            return Ok(ExitCode::from(worst_exit));
        }
        Cmd::Migrate { paths, in_place } => {
            return migrate_cmd::cmd_migrate(paths, in_place).await;
        }
        Cmd::Annotate {
            input,
            output,
            annotations,
            compression,
            font,
        } => {
            return cmd_annotate(input, output, annotations, compression, font).await;
        }
        Cmd::Authoring { action } => match action {
            AuthoringAction::Suggest {
                partial,
                port,
                device,
            } => {
                return authoring::cmd_suggest(runner_dial_port(port, device.as_deref())?, partial)
                    .await;
            }
            AuthoringAction::Generate {
                input,
                format,
                output,
                app_id,
                test_fn_name,
            } => {
                return authoring::cmd_generate(input, format, output, app_id, test_fn_name).await;
            }
            AuthoringAction::TapRecord {
                output,
                duration,
                format,
                port,
                device,
                app_id,
                test_fn_name,
            } => {
                // The run_port ladder, with the Android runner's 28080 as
                // the final rung: tap-record is Android-only today.
                let port = port
                    .or_else(|| {
                        device
                            .as_deref()
                            .and_then(lookup_registered)
                            .and_then(|sim| sim.runner_port)
                    })
                    .unwrap_or(smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT);
                return authoring::cmd_tap_record(
                    port,
                    duration,
                    format,
                    output,
                    app_id,
                    test_fn_name,
                )
                .await;
            }
            AuthoringAction::CaptureTree {
                output,
                port,
                device,
            } => {
                return authoring::cmd_capture_tree(
                    runner_dial_port(port, device.as_deref())?,
                    output,
                )
                .await;
            }
            AuthoringAction::DiffTree {
                baseline,
                port,
                device,
            } => {
                return authoring::cmd_diff_tree(
                    runner_dial_port(port, device.as_deref())?,
                    baseline,
                )
                .await;
            }
            AuthoringAction::Propose {
                flow,
                bundle,
                output,
            } => {
                return authoring::cmd_propose(flow, bundle, output).await;
            }
            AuthoringAction::Record {
                output,
                duration_secs,
                interval_ms,
                port,
                device,
                app_id,
            } => {
                return authoring::cmd_record_session(
                    runner_dial_port(port, device.as_deref())?,
                    duration_secs,
                    interval_ms,
                    output,
                    app_id,
                )
                .await;
            }
        },
    }
    Ok(ExitCode::SUCCESS)
}

/// CLI wrapper around `smix_annotate::Annotator`.
async fn cmd_annotate(
    input: PathBuf,
    output: PathBuf,
    annotations: Vec<String>,
    compression: String,
    font: Option<PathBuf>,
) -> Result<ExitCode, CliError> {
    use smix_annotate::{Annotator, Compression};
    let png = std::fs::read(&input)
        .map_err(|e| CliError::Other(format!("read {}: {e}", input.display())))?;
    let mut ann = Annotator::new(&png)
        .map_err(|e| CliError::Other(format!("decode {}: {e}", input.display())))?;
    if let Some(fp) = &font {
        let font_bytes = std::fs::read(fp)
            .map_err(|e| CliError::Other(format!("read font {}: {e}", fp.display())))?;
        ann = ann.font(font_bytes);
    }
    for spec in &annotations {
        let a = annotation_spec::parse_annotation_spec(spec)
            .map_err(|e| CliError::Other(format!("annotation `{spec}`: {e}")))?;
        ann = ann.add(a);
    }
    let comp = match compression.to_lowercase().as_str() {
        "fast" => Compression::Fast,
        "balanced" => Compression::Balanced,
        "aggressive" => Compression::Aggressive,
        other => {
            return Err(CliError::Other(format!(
                "unknown compression preset `{other}`"
            )));
        }
    };
    ann = ann.compression(comp);
    let bytes = ann
        .render()
        .map_err(|e| CliError::Other(format!("render: {e}")))?;
    std::fs::write(&output, bytes)
        .map_err(|e| CliError::Other(format!("write {}: {e}", output.display())))?;
    eprintln!("smix annotate: wrote {}", output.display());
    Ok(ExitCode::SUCCESS)
}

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
async fn with_device_lease<'a, F, Fut, T>(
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
    let leases = smix_capsule::runner::machine_leases().map_err(CliError::Other)?;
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
        .map_err(|e| CliError::Other(e.to_string()))?;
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
struct RunLease {
    leases: smix_lease::store::LeaseDir,
    device_id: String,
    inherited: Vec<smix_lease::Resource>,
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
fn hold_run_lease(udid: Option<&str>) -> Result<Option<RunLease>, CliError> {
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

/// Refuse a destructive action on a physical device that has not opted in.
///
/// Reads the class out of the registry and hands the one bit that matters
/// to `smix_lease::may_destroy`, which is where the rule lives. An
/// unregistered ref is not gated here — resolution already refused it, and
/// a second refusal with a different reason would be confusing.
/// Whether this verb can take something away from a device somebody
/// carries.
///
/// Named here, once, so the test that requires every variant to be
/// classified reads the same judgement the runtime uses. `exec` is on
/// the list because it runs an arbitrary command: whatever the worst
/// thing that command can do is, this verb can do it.
fn is_destructive(action: &SimAction) -> bool {
    // Exhaustive, for the reason `sim_verb_supports` is: a new verb has
    // to say whether it destroys something before this compiles. As a
    // `matches!` it listed four verbs and called everything else safe,
    // and `exec` — which runs an arbitrary command on the device — was
    // absent from that list for as long as it existed. A gate whose
    // default answer is "harmless" is one nobody has to remember to
    // update, which is the same as not having it.
    match action {
        SimAction::Erase { .. }
        // takes the simulator's wallpaper and clock face
        | SimAction::Repair { .. }
        | SimAction::Uninstall { .. }
        | SimAction::ClearData(_)
        | SimAction::KeychainReset { .. }
        // removes the whole device
        | SimAction::Delete { .. }
        | SimAction::Exec { .. } => true,

        SimAction::List { .. }
        | SimAction::Budget(_)
        | SimAction::Create(_)
        | SimAction::Register { .. }
        | SimAction::Resolve { .. }
        | SimAction::Migrate { .. }
        | SimAction::Unregister { .. }
        | SimAction::AllowDestructive { .. }
        | SimAction::Boot { .. }
        | SimAction::Shutdown { .. }
        | SimAction::Screenshot { .. }
        // A fold is undone by the next fold.
        | SimAction::Posture { .. }
        | SimAction::Launch { .. }
        | SimAction::Terminate(_)
        | SimAction::Install { .. }
        | SimAction::Openurl { .. }
        // A route to this machine takes nothing off the device.
        | SimAction::Reverse { .. }
        // Arranging the screen and reading what is on it. The two
        // writers change a setting the same verb changes back; the two
        // readers change nothing at all.
        | SimAction::Wake { .. }
        | SimAction::StayAwake { .. }
        | SimAction::Frontmost { .. }
        | SimAction::Crashes { .. }
        | SimAction::Log(_)
        | SimAction::Split(_)
        // A permission grant is the app's, and revoking is the same
        // verb with the other argument. `privacy_reset_all` is the
        // destructive one, and it is not this.
        | SimAction::Permission(_)
        | SimAction::Push(_)
        | SimAction::Notification(_)
        | SimAction::Lock(_)
        | SimAction::Appearance(_)
        | SimAction::Accessibility(_)
        | SimAction::Settings(_)
        | SimAction::Navigation(_)
        | SimAction::Orientation(_)
        | SimAction::Keyboard(_)
        | SimAction::Locale(_) => false,
    }
}

/// The governance gate, for every verb, before any of them runs.
///
/// It used to be called inside three match arms, and the comment above
/// `guard_sim_verb` had already explained why that fails: "putting it
/// inside the arms would mean remembering it in each — and the arms
/// that most needed it are exactly the ones nobody remembered." `exec`
/// was one nobody remembered.
///
/// Before `guard_sim_verb`, deliberately. Both refuse a destructive
/// verb on a physical device, but they answer different questions —
/// this one says the rule and how to lift it, the other says simctl
/// cannot reach that device. A reader told the second learns a plumbing
/// detail and goes looking for another route; a reader told the first
/// learns the rule. The device was safe either way only because simctl
/// happens not to reach phones, which the guard's own comment noted
/// "stopped holding the day a `devicectl` path appeared".
fn guard_destructive_action(action: &SimAction) -> Result<(), CliError> {
    if !is_destructive(action) {
        return Ok(());
    }
    let Some(device) = sim_action_device(action) else {
        return Ok(());
    };
    guard_destructive(device)
}

fn guard_destructive(device_ref: &str) -> Result<(), CliError> {
    let reg = load_registry().registry;
    let Some(sim) = reg.lookup(device_ref) else {
        // Not registered, and still here — so `resolve_device` let it
        // through, which it only does for a simulator the platform
        // lists. Those were never gated: erasing one costs a minute of
        // rebuilding.
        //
        // This used to be the gate's blind spot rather than its
        // conclusion: an unregistered device of *any* kind was waved
        // through, and what stopped a phone was `simctl` refusing to
        // recognise it downstream. That is a property of the executor,
        // not of this guard, and it stopped holding the day a
        // `devicectl` path appeared.
        return Ok(());
    };
    smix_lease::may_destroy(
        device_ref,
        smix_lease::DeviceClass {
            physical: sim.kind.is_physical(),
            destructive_opt_in: sim.destructive_opt_in,
        },
    )
    .map_err(|e| CliError::Other(e.to_string()))
}

/// Which tool takes a physical iPhone's picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhoneScreenshotRoute {
    /// `devicectl device capture screenshot` — nothing has to be up.
    Devicectl,
    /// The runner's `XCUIScreen` — the runner has to be up.
    Runner,
}

/// Decide it from what the phone says it offers.
///
/// `offers_capture` is whether the device lists CoreDevice's screenshot
/// capability, or `None` when devicectl could not be asked or does not
/// list the phone. Xcode 27's devicectl lists it for a connected iPhone;
/// Xcode <= 26's lists no such thing, and there the runner is the only
/// way a phone is seen. A decision on evidence, taken before anything is
/// tried — not one route attempted and the other reached by failing.
fn phone_screenshot_route(offers_capture: Option<bool>) -> PhoneScreenshotRoute {
    match offers_capture {
        Some(true) => PhoneScreenshotRoute::Devicectl,
        Some(false) | None => PhoneScreenshotRoute::Runner,
    }
}

/// smix workspace root = nearest ancestor with a `.smix/` dir (env
/// SMIX_WORKSPACE overrides discovery).
fn smix_workspace_root() -> Result<PathBuf, CliError> {
    if let Some(p) = std::env::var_os("SMIX_WORKSPACE") {
        return Ok(PathBuf::from(p));
    }
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Other(format!("cannot determine cwd: {e}")))?;
    smix_capsule::runner::workspace_root(&cwd).ok_or_else(|| {
        CliError::Other(format!(
            "no .smix/ workspace found upward from {} — cd into the smix \
             workspace or set SMIX_WORKSPACE",
            cwd.display()
        ))
    })
}

/// Build the simctl argv for an exec passthrough: `{udid}` placeholder
/// substitution when present, otherwise UDID injected right after the verb
/// (simctl's device position for every device-taking subcommand).
/// Catch a udid passed where the alias already implied one.
///
/// `smix sim exec insight openurl <UDID> "insight://…"` shifts the URL
/// into simctl's device slot, and simctl answers
/// `Simulator device failed to open <UDID>. (OSStatus error -50)` —
/// which names neither the mistake nor the fix. The device is part of
/// `sim exec`'s own shape, so a second one is always a mistake.
///
/// Only for verbs whose arity is known. A passthrough that guessed at
/// every verb would refuse the ones it had not heard of, and the point
/// of a passthrough is the verbs nobody thought about.
fn exec_arity_complaint(verb: &str, args: &[String]) -> Option<String> {
    const DEVICE_IMPLIED: &[&str] = &["openurl", "launch", "terminate", "install", "uninstall"];
    if !DEVICE_IMPLIED.contains(&verb) {
        return None;
    }
    let looks_like_udid =
        |a: &String| a.len() == 36 && a.split('-').map(str::len).eq([8, 4, 4, 4, 12]);
    let stray = args.iter().position(looks_like_udid)?;
    Some(format!(
        "`{verb}` takes no device argument — `sim exec <ALIAS|UDID>` already named one, \
         and simctl would read `{}` as the device and everything after it shifted by one. \
         Drop it: `smix sim exec <ALIAS> {verb} {}`",
        args[stray],
        args.iter()
            .enumerate()
            .filter(|(i, _)| *i != stray)
            .map(|(_, a)| a.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ))
}

fn exec_argv(verb: &str, udid: &str, args: &[String]) -> Vec<String> {
    let mut argv = vec![verb.to_string()];
    if args.iter().any(|a| a == "{udid}") {
        argv.extend(args.iter().map(|a| {
            if a == "{udid}" {
                udid.to_string()
            } else {
                a.clone()
            }
        }));
    } else {
        argv.push(udid.to_string());
        argv.extend(args.iter().cloned());
    }
    argv
}

async fn cmd_sim_exec(device: &str, verb: &str, args: &[String]) -> Result<ExitCode, CliError> {
    let udid = resolve_device(device)?;
    if let Some(complaint) = exec_arity_complaint(verb, args) {
        return Err(CliError::Other(complaint));
    }
    let argv = exec_argv(verb, &udid, args);
    // exec(2), not spawn: the caller's pid becomes simctl itself, so shell
    // job control (`& ... kill -INT $!`) reaches simctl directly — required
    // for recordVideo, whose output is only finalized on a clean SIGINT.
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new("xcrun")
        .arg("simctl")
        .args(&argv)
        .exec();
    Err(CliError::Other(format!("exec xcrun simctl: {err}")))
}

/// `smix runner install --path <dir>`: that directory, replaced whole,
/// the previous tree kept beside it.
fn runner_install_into(target: &Path, force: bool) -> Result<(), CliError> {
    // An explicit path is one directory the caller owns:
    // replaced whole, the previous tree kept beside it.
    if !force
        && smix_runner_sources::stamp_is_current(
            smix_runner_sources::read_installed_version(target)
                .map_err(|e| CliError::Other(format!("runner install: {e}")))?
                .as_deref(),
        )
    {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).",
            target.display(),
            smix_runner_sources::SOURCES_VERSION
        );
        return Ok(());
    }
    let report = smix_runner_sources::extract_to(target, true)
        .map_err(|e| CliError::Other(format!("runner install: {e}")))?;
    let backup_note = report
        .backup
        .as_ref()
        .map(|b| format!(" (previous tree backed up to {})", b.display()))
        .unwrap_or_default();
    // Said out loud rather than done quietly:
    // deleting a directory the user never asked
    // about should not be something they discover
    // from `du`.
    let pruned_note = if report.pruned_backups.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} older backup tree(s), keeping the newest {}.",
            report.pruned_backups.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    println!(
        "runner install: extracted {} files at v{} into {}{}.{}",
        report.file_count,
        report.version_written,
        target.display(),
        backup_note,
        pruned_note
    );
    Ok(())
}

/// `smix runner install` with no path: the tree for this binary's sources
/// under the machine directory, which `runner up` would have extracted
/// anyway. `--force` removes that tree first — only this binary's; other
/// sources' trees, and a build running in one of them, are not touched.
fn runner_install_default(force: bool) -> Result<(), CliError> {
    let machine = smix_lease::store::machine_root().ok_or_else(|| {
        CliError::Other(
            "runner install: no HOME or XDG_DATA_HOME, so there is no machine directory".into(),
        )
    })?;
    let dir = smix_runner_sources::tree_dir(&machine, smix_runner_sources::RunnerPlatform::Ios);
    if force && dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| {
            CliError::Other(format!(
                "runner install --force: removing {}: {e}",
                dir.display()
            ))
        })?;
    }
    let ensured =
        smix_runner_sources::ensure_tree(&machine, smix_runner_sources::RunnerPlatform::Ios)
            .map_err(|e| CliError::Other(format!("runner install: {e}")))?;
    let pruned_note = if ensured.pruned.is_empty() {
        String::new()
    } else {
        format!(
            " Removed {} tree(s) of older sources, keeping the {} most recently used.",
            ensured.pruned.len(),
            smix_runner_sources::BACKUPS_KEPT
        )
    };
    if ensured.extracted {
        println!(
            "runner install: extracted v{} into {}.{pruned_note}",
            smix_runner_sources::SOURCES_VERSION,
            ensured.dir.display()
        );
    } else {
        println!(
            "runner install: {} already holds v{} — nothing to do (pass --force to re-extract).{pruned_note}",
            ensured.dir.display(),
            smix_runner_sources::SOURCES_VERSION
        );
    }
    Ok(())
}

/// Snapshot the current set of `.ips` filenames under
/// `~/Library/Logs/DiagnosticReports/` matching the target bundle id
/// (or every `.ips` entry when `bundle_id` is None).
/// Used before / after each flow attempt so retry attribution can
/// diff the sets and attribute any new `.ips` to the attempt that
/// generated it.
///
/// Best-effort: returns empty on unreadable directory. Cost per call:
/// a single readdir + up to ~30 filename comparisons on a typical
/// developer machine.
fn ips_snapshot(bundle_id: Option<&str>) -> std::collections::HashSet<String> {
    let mut set: std::collections::HashSet<String> = Default::default();
    let Some(home) = std::env::var_os("HOME") else {
        return set;
    };
    let dir = std::path::PathBuf::from(home).join("Library/Logs/DiagnosticReports");
    let Ok(read_dir) = std::fs::read_dir(&dir) else {
        return set;
    };
    // Match logic: when `bundle_id` is set, look for the last
    // component after the final `.` — bundle-id-shaped names
    // (com.foo.bar) match against the .ips filename prefix in
    // heuristic-match mode. When None, include EVERY `.ips` file:
    // callers use this snapshot as a before/after diff around a flow
    // run, so time-bounding does the relevance filtering — any crash
    // report that appears during the flow window is a candidate
    // regardless of process name.
    let bundle_leaf = bundle_id
        .and_then(|b| b.rsplit('.').next())
        .map(|s| s.to_lowercase());
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".ips") {
            continue;
        }
        let interesting = match &bundle_leaf {
            Some(leaf) => name.contains(leaf),
            None => true,
        };
        if interesting {
            set.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    set
}

/// Read the last `n` lines from `path`. Seeks
/// from EOF backward in 8 KB chunks, splitting on `\n`, until it has
/// gathered `n` lines or reached BOF. Handles the "file smaller than
/// one chunk" and "file has no trailing newline" cases. Returns
/// oldest → newest ordered lines with newlines stripped.
///
/// Not tokio — this is called from a sync context (dump command is
/// sync-shaped inside an async fn) and the operation is one-shot at
/// dump time. For streaming tail during a run, use
/// `smix_metro_log::subscriber::FileTailSubscriber` which handles the
/// growing-file case.
fn tail_lines(path: &Path, n: usize) -> std::io::Result<Vec<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let end = f.seek(SeekFrom::End(0))?;
    if end == 0 || n == 0 {
        return Ok(Vec::new());
    }
    let chunk_size: u64 = 8192;
    let mut pos = end;
    let mut buf: Vec<u8> = Vec::new();
    let mut line_count = 0usize;
    // Read backward until we have n+1 newlines (so we can drop the
    // partial line at the start) or we hit BOF.
    while pos > 0 && line_count <= n {
        let read_from = pos.saturating_sub(chunk_size);
        let read_len = (pos - read_from) as usize;
        pos = read_from;
        f.seek(SeekFrom::Start(read_from))?;
        let mut chunk = vec![0u8; read_len];
        f.read_exact(&mut chunk)?;
        chunk.append(&mut buf);
        buf = chunk;
        line_count = buf.iter().filter(|&&b| b == b'\n').count();
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if lines.len() > n {
        lines = lines.split_off(lines.len() - n);
    }
    Ok(lines)
}

async fn cmd_session(action: SessionAction) -> Result<(), CliError> {
    match action {
        SessionAction::State { port, device } => {
            let p = runner_dial_port(port, device.as_deref())?;
            let client = runner_target::runner_client(p);
            let sessions = match client.list_sessions().await {
                Ok(resp) => serde_json::to_value(&resp.sessions).unwrap_or(serde_json::Value::Null),
                // Read-only: an unreachable runner is a state to report,
                // not an error to fail on — say so rather than pretend.
                Err(e) => serde_json::json!({ "unreachable": e.to_string() }),
            };
            let report = serde_json::json!({
                "port": p,
                "device": device,
                "sessions": sessions,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&report).unwrap_or_default()
            );
            Ok(())
        }
    }
}

async fn cmd_diagnostic(action: DiagnosticAction) -> Result<(), CliError> {
    match action {
        DiagnosticAction::Store { root } => {
            let store = smix_store::Store::open(&root)
                .map_err(|e| CliError::Other(format!("open store at {}: {e}", root.display())))?;
            let dumped = store
                .dump_json()
                .map_err(|e| CliError::Other(format!("dump store: {e}")))?;
            println!("{dumped}");
        }
        DiagnosticAction::Dump {
            json,
            metro_log,
            metro_log_tail_lines,
            runner_port: port,
        } => {
            let port = act::runner_port(port)?;
            let client = smix_runner_client::HttpRunnerClient::new(port);
            let mut resp = match client.diagnostic_dump().await {
                Ok(r) => r,
                Err(e) => {
                    eprintln!(
                        "warning: /diagnostic/dump unreachable ({e}); \
                         showing client-side ring buffer only"
                    );
                    smix_runner_wire::DiagnosticDumpResponse::default()
                }
            };
            // CLI-side metro log tail. Read at
            // dump time from the file path (not from the runner) so
            // it works even when the runner never saw the log tail
            // and doesn't require the runner to have been booted
            // with a subscriber. See smix-metro-log FileTailSubscriber
            // for the runtime path used by `smix run`'s
            // `expect.signal` / `expect.signals` verbs.
            if let Some(ref path) = metro_log {
                match tail_lines(path, metro_log_tail_lines) {
                    Ok(lines) => resp.metro_log_tail = lines,
                    Err(e) => {
                        eprintln!(
                            "warning: --metro-log {} unreadable ({e}); \
                             metro log tail will be empty in dump",
                            path.display()
                        );
                    }
                }
            }
            // Overlay CLI-side resetAppData
            // counters onto the wire response before display. The
            // runner never sees resetAppData dispatches (they're
            // host-side simctl-openurl calls), so the wire counters
            // for these fields arrive as 0; we merge from the
            // CLI-persisted store.
            let reset_counters = smix_simctl::reset_app_data_counters_snapshot();
            resp.session_counters.reset_app_data_total = reset_counters.reset_app_data_total;
            resp.session_counters.reset_app_data_timed_out =
                reset_counters.reset_app_data_timed_out;
            // Overlay per-flow retry attribution from the
            // CLI-persisted store. Runner side never sees flow-level
            // retry (it's CLI-orchestrated), so wire arrives empty and
            // we merge from disk here.
            let recent_flows = smix_simctl::recent_flow_attempts();
            resp.recent_flows = recent_flows
                .into_iter()
                .map(|f| {
                    let mut rec = smix_runner_wire::FlowAttemptRecord::default();
                    rec.flow_name = f.flow_name;
                    rec.attempts = f
                        .attempts
                        .into_iter()
                        .map(|a| {
                            let mut w = smix_runner_wire::FlowAttempt::default();
                            w.attempt_index = a.attempt_index;
                            w.status = a.status;
                            w.error_class = a.error_class;
                            w.ips_generated = a.ips_generated;
                            w.wall_ms = a.wall_ms;
                            w
                        })
                        .collect();
                    rec
                })
                .collect();
            let client_side = smix_simctl::recent_subprocesses();

            if json {
                let payload = serde_json::json!({
                    "runner": resp,
                    "clientSubprocesses": client_side.iter().map(|r| serde_json::json!({
                        "argv": r.argv,
                        "exitCode": r.exit_code,
                        "wallMs": r.wall_ms,
                        "stderrHead": r.stderr_head,
                        "timestampMs": r.timestamp.duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64).unwrap_or(0),
                    })).collect::<Vec<_>>(),
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).unwrap_or_default()
                );
                return Ok(());
            }

            println!("=== runner runtime snapshot ===");
            println!("uptime:         {}ms", resp.uptime_ms);
            println!("sim health:     {}", resp.sim_health);
            if let Some(pid) = resp.supervisor_pid {
                println!("supervisor pid: {pid}");
            } else {
                println!("supervisor pid: (none)");
            }
            println!();
            println!("=== open sessions ({}) ===", resp.sessions.len());
            for s in &resp.sessions {
                println!(
                    "  {:<38} {:<40} openedAtMs={} lastActivatedAtMs={}",
                    s.session_id, s.bundle_id, s.opened_at_ms, s.last_activated_at_ms
                );
            }
            println!();
            // Surface the always-emitted counter fields so callers
            // can numerically check "did the observability actually
            // reach this workload" without dropping into `--json`.
            let ac = &resp.alive_cache;
            println!("=== app-alive cache counters ===");
            println!(
                "  wired={} markDead={} markAlive={} suppressHit={} suppressMiss={}",
                ac.wired,
                ac.mark_dead_total,
                ac.mark_alive_total,
                ac.suppress_hit_total,
                ac.suppress_miss_total,
            );
            println!(
                "  reprobeAttempted={} reprobeSucceeded={} reprobeInvalidatedEarly={} reprobeExhaustedWindow={}",
                ac.reprobe_attempted_total,
                ac.reprobe_succeeded_total,
                ac.reprobe_invalidated_early,
                ac.reprobe_exhausted_window,
            );
            let sc = &resp.session_counters;
            println!();
            println!("=== session lifecycle counters (cumulative, survive close) ===");
            println!(
                "  opened={} closed={} relaunch={} terminate={} launch={}",
                sc.opened_total,
                sc.closed_total,
                sc.relaunch_app_total,
                sc.terminate_app_total,
                sc.launch_app_total,
            );
            println!(
                "  terminate: viaXCUIApplication={} viaFallback={}  # fallback>0 = cooperative terminate failed → potential .ips writes",
                sc.terminate_app_via_xcuiapplication, sc.terminate_app_via_fallback,
            );
            println!(
                "  launch:    reachedForeground={} timedOutBeforeForeground={}  # timedOut>0 → next call may fire during launch → bug_type 309",
                sc.launch_app_reached_foreground, sc.launch_app_timed_out_before_foreground,
            );
            // resetAppData + interactive fingerprint.
            println!(
                "  resetAppData: total={} timedOut={}  # timedOut>0 → URL scheme fired but reset-complete log-line never arrived",
                sc.reset_app_data_total, sc.reset_app_data_timed_out,
            );
            println!(
                "  interactive: reachedInteractive={} timedOutBeforeInteractive={}  # timedOut>0 → process foreground but a11y tree unusable (splash / dev-launcher / sparse annotation)",
                sc.launch_app_reached_interactive, sc.launch_app_timed_out_before_interactive,
            );
            // Top-level lastInteractiveNamedIds sample.
            if !resp.last_interactive_named_ids.is_empty() {
                println!(
                    "  lastInteractiveNamedIds ({}): {}",
                    resp.last_interactive_named_ids.len(),
                    resp.last_interactive_named_ids.join(", "),
                );
            } else {
                println!(
                    "  lastInteractiveNamedIds: []  # no launch has completed with a non-empty sample yet",
                );
            }
            println!();
            // External metro log tail. Only printed
            // when the user passed `--metro-log <path>` to this dump
            // command; the runner doesn't buffer for us.
            if !resp.metro_log_tail.is_empty() {
                println!(
                    "=== metro log tail (last {} of file) ===",
                    resp.metro_log_tail.len()
                );
                for line in &resp.metro_log_tail {
                    println!("  {}", line);
                }
                println!();
            }
            // Retry-attribution roll-up.
            if !resp.recent_flows.is_empty() {
                println!("=== recent flows (retry attribution) ===");
                for flow in &resp.recent_flows {
                    println!("  flow: {}", flow.flow_name);
                    for attempt in &flow.attempts {
                        let err = attempt
                            .error_class
                            .as_deref()
                            .map(|c| format!(" errorClass={c}"))
                            .unwrap_or_default();
                        let ips = attempt
                            .ips_generated
                            .as_deref()
                            .map(|p| format!(" ipsGenerated={p}"))
                            .unwrap_or_default();
                        println!(
                            "    attempt #{} status={} wallMs={}{}{}",
                            attempt.attempt_index, attempt.status, attempt.wall_ms, err, ips,
                        );
                    }
                }
                println!();
            }
            println!(
                "=== runner-side subprocesses (last {} of {}) ===",
                resp.recent_subprocesses.len().min(20),
                resp.recent_subprocesses.len(),
            );
            for r in resp.recent_subprocesses.iter().rev().take(20) {
                let code = r
                    .exit_code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "-".into());
                let head = if r.stderr_head.is_empty() {
                    String::new()
                } else {
                    format!(" err={:?}", r.stderr_head)
                };
                println!(
                    "  {:>13}ms  code={:>3}  {}{}",
                    r.wall_ms,
                    code,
                    r.argv.join(" "),
                    head
                );
            }
            println!();
            println!(
                "=== client-side subprocesses (last {} of {}) ===",
                client_side.len().min(20),
                client_side.len(),
            );
            for r in client_side.iter().rev().take(20) {
                let code = r
                    .exit_code
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "-".into());
                let head = if r.stderr_head.is_empty() {
                    String::new()
                } else {
                    format!(" err={:?}", r.stderr_head)
                };
                println!(
                    "  {:>13}ms  code={:>3}  simctl {}{}",
                    r.wall_ms,
                    code,
                    r.argv.join(" "),
                    head
                );
            }
        }
    }
    Ok(())
}

async fn cmd_init(
    simctl: &SimctlClient,
    alias: Option<&str>,
    device: Option<&str>,
    app: Option<&Path>,
) -> Result<(), CliError> {
    // Make this tree a workspace first, before anything here can refuse.
    //
    // `.smix/` is what `runner up` walks up to find, and where a run's
    // traces, cells and runner state go — checkout-scoped facts, which
    // the move of device records to the machine did not touch. It used
    // to appear as a side effect of writing the registry into it; once
    // the registry went elsewhere, nothing created it, and on a machine
    // that had never run smix `init` reported success while the next
    // command answered "no .smix/ workspace found upward". CI found it
    // on a clean runner; here every tree already had one from before.
    //
    // Before the device is resolved rather than after, because which
    // simulator you name is a separate question from whether this tree
    // is a place smix can work in. An `init` that cannot find your
    // device should still leave you somewhere to run the next one.
    let cwd = std::env::current_dir()
        .map_err(|e| CliError::Other(format!("cannot determine cwd: {e}")))?;
    let workspace = cwd.join(".smix");
    std::fs::create_dir_all(&workspace)
        .map_err(|e| CliError::Other(format!("create {}: {e}", workspace.display())))?;
    // Omitted --alias derives from the project directory's name.
    let alias = alias
        .map(str::to_string)
        .unwrap_or_else(|| init::default_project_alias(&cwd));

    let devices = simctl.list_devices().await?;
    let candidates: Vec<init::Candidate> = devices
        .iter()
        .filter(|d| d.is_available)
        .map(|d| init::Candidate {
            udid: d.udid.clone(),
            name: d.name.clone(),
        })
        .collect();

    // The same resolution `smix sim register` uses. Init writing
    // anywhere else would produce a registry the rest of smix does not
    // read, which is worse than not writing one.
    let path = registry_path()?;
    // Every alias this machine already answers to, not just the ones in
    // the book being written: an alias that collides with another
    // checkout's is a name that means two devices depending on where you
    // stand, which is the thing this scope move exists to end.
    let existing: Vec<String> = load_registry().registry.sims().keys().cloned().collect();

    let plan = match init::plan_init(&candidates, &alias, device, &existing) {
        Ok(plan) => plan,
        Err(refusal) => {
            return Err(CliError::Other(format!(
                "{}\n{}",
                refusal.reason, refusal.remedy
            )));
        }
    };

    let sim = devices
        .iter()
        .find(|d| d.udid == plan.udid)
        .map(|d| registry::RegisteredSim {
            udid: d.udid.to_ascii_uppercase(),
            device_name: d.name.clone(),
            runtime: d.runtime_identifier.clone(),
            device_type: d.device_type_identifier.clone(),
            avd_name: None,
            runner_port: None,
            locale: None,
            // Same reason as `sim register`: this came from simctl, which
            // lists simulators and nothing else.
            kind: registry::DeviceKind::Simulator,
            destructive_opt_in: false,
        })
        .ok_or_else(|| CliError::Other(format!("device {} vanished mid-init", plan.udid)))?;
    SimRegistry::register(&path, &plan.alias, sim)
        .map_err(|e| CliError::Other(format!("register: {e}")))?;
    host::forget();

    // Record which device this project defaults to — a pointer (the alias
    // string, keyed by the project path) in the machine store, so a later
    // `smix run` here needs no --device. The alias's facts (UDID, kind)
    // stay in the registry; only the pointer is per-project.
    SimRegistry::set_project_alias(&path, &project_key(), &plan.alias)
        .map_err(|e| CliError::Other(format!("record project device: {e}")))?;

    println!(
        "registered `{}` -> {} in {} (this project's default device)",
        plan.alias,
        plan.udid,
        path.display()
    );

    // Registering a device is half of what someone arrives with; the other
    // half is an app. Installing it here is what lets the next command
    // carry a real bundle id instead of a placeholder to fill in.
    let bundle = match app {
        Some(app_path) => {
            // simctl refuses to install on a shut-down device, and a device
            // that was just registered is shut down. Booting is part of
            // installing here, not a step to leave someone to discover from
            // a raw CoreSimulator error code.
            // The boot is recorded like any other; it was not, and `smix
            // down` left running a simulator smix had turned on.
            budget::check_boot(&plan.udid, 0)
                .await
                .map_err(CliError::Other)?;
            let claim = boot_record::claim_before_boot(simctl, &plan.udid)
                .await
                .map_err(CliError::Other)?;
            if let Err(e) = simctl.boot(&plan.udid).await
                && !e.to_string().contains("current state: Booted")
            {
                return Err(CliError::Other(format!("boot {}: {e}", plan.udid)));
            }
            boot_record::record_simulator_boot(&plan.udid, claim);
            let id = bundle_id_of(app_path)?;
            simctl
                .install(&plan.udid, &app_path.display().to_string())
                .await
                .map_err(|e| CliError::Other(format!("install {}: {e}", app_path.display())))?;
            println!("installed {} ({id})", app_path.display());
            Some(id)
        }
        None => None,
    };

    println!();
    match bundle {
        Some(id) => println!("next: smix capsule up {} --bundle {id}", plan.alias),
        None => println!(
            "next: smix capsule up {} --bundle <your.bundle.id>",
            plan.alias
        ),
    }
    println!("      boots the device and starts the runner that carries every tap and query");
    Ok(())
}

/// The bundle id declared by an `.app`.
///
/// Read rather than asked for: it is already inside the bundle, and making
/// someone supply it is asking them to retype something they have no
/// reason to know by heart.
fn bundle_id_of(app: &Path) -> Result<String, CliError> {
    let plist = app.join("Info.plist");
    if !plist.exists() {
        return Err(CliError::Other(format!(
            "{} has no Info.plist — is it an .app bundle?",
            app.display()
        )));
    }
    let out = std::process::Command::new("plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(&plist)
        .output()
        .map_err(|e| CliError::Other(format!("plutil: {e}")))?;
    if !out.status.success() {
        return Err(CliError::Other(format!(
            "{} declares no CFBundleIdentifier",
            plist.display()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// One Android device as `adb devices -l` reports it.
struct AndroidDevice {
    serial: String,
    state: String,
    model: String,
    release: String,
    registered: bool,
}

/// Parse `adb devices -l` output.
///
/// Split out from the call so the parsing is testable without a device:
/// the shape of that output is the only thing worth asserting, and it
/// is not worth an emulator to assert it.
fn parse_adb_devices(list: &str) -> Vec<(String, String, String)> {
    list.lines()
        .skip_while(|l| l.starts_with("List of devices"))
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?.to_string();
            let state = fields.next()?.to_string();
            let model = fields
                .find_map(|f| f.strip_prefix("model:"))
                .unwrap_or("")
                .to_string();
            Some((serial, state, model))
        })
        .collect()
}

/// Whether `sim list` may open a shell on `serial` to read its release.
///
/// A phone that is attached and not registered is unreachable (§9#1):
/// that holds for a read as much as for an install. `adb devices -l`
/// already names it and its model, which is all a listing needs; its
/// release is left unasked.
fn may_ask_release(serial: &str, registered: bool) -> bool {
    registered || smix_simctl::registry::is_emulator_serial(serial)
}

/// Every Android device adb can see, with its OS release.
///
/// A machine with no adb has no Android devices, which is the truthful
/// answer rather than an error — the same way `simctl_knows` answers no
/// on a machine with no Xcode.
fn android_devices() -> Vec<AndroidDevice> {
    let registry = load_registry().registry;
    // An adb that cannot start has said why, once, on stderr.
    let Ok(out) = smix_adb::std_command().map(|mut adb| adb.args(["devices", "-l"]).output())
    else {
        return Vec::new();
    };
    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_adb_devices(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .map(|(serial, state, model)| {
            let registered = registry.lookup(&serial).is_some();
            if !may_ask_release(&serial, registered) {
                return AndroidDevice {
                    serial,
                    state,
                    model,
                    release: String::new(),
                    registered,
                };
            }
            let release = std::process::Command::new(&smix_adb::adb_path().0)
                .args([
                    "-s",
                    &serial,
                    "shell",
                    "getprop",
                    "ro.build.version.release",
                ])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            AndroidDevice {
                serial,
                state,
                model,
                release,
                registered,
            }
        })
        .collect()
}

#[derive(Debug)]
enum CliError {
    Simctl(DeviceControlError),
    Registry(RegistryError),
    /// Another live session holds the device; see `device_in_use`.
    DeviceInUse(String),
    Other(String),
}

impl From<DeviceControlError> for CliError {
    fn from(e: DeviceControlError) -> Self {
        CliError::Simctl(e)
    }
}

impl From<RegistryError> for CliError {
    fn from(e: RegistryError) -> Self {
        CliError::Registry(e)
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CliError::Simctl(e) => write!(f, "{e}"),
            CliError::Registry(e) => write!(f, "{e}"),
            CliError::DeviceInUse(s) | CliError::Other(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for CliError {}

/// Refuse `runner up` flags that only the iOS path implements.
///
/// The Android branch reads `--runner-port` and nothing else. It used to
/// accept the other three silently: `--bundle` went nowhere (the Android
/// runner is `am instrument`-hosted and learns its target from the
/// `App-Bundle-Id` header on each request, not at startup), so its help
/// text — "Required: `runner up` refuses to start without one" — was
/// false on this platform; `--runner-project` points at an .xcodeproj;
/// and `--supervise` promises a sidecar that `runner supervise` has no
/// Android path for at all, which is the worst of the three, because a
/// user who asked for supervision and got none is told nothing.
///
/// Same species as the four defects fixed the same week — a parameter
/// accepted and dropped — but one branch deep, where a scan for "clap
/// fields nobody reads" cannot see it: every one of these IS read, on
/// the other platform.
fn reject_ios_only_up_flags(runner_project: bool, supervise: bool) -> Result<(), String> {
    let offenders: Vec<&str> = [
        (runner_project, "--runner-project"),
        (supervise, "--supervise"),
    ]
    .into_iter()
    .filter_map(|(given, name)| given.then_some(name))
    .collect();

    if offenders.is_empty() {
        return Ok(());
    }

    Err(format!(
        "runner up --platform android does not implement {}: {} iOS-only. \
         Drop the flag — the Android runner builds no Xcode project and has no \
         supervise sidecar. What applies on this platform: --runner-port, \
         --bundle (the app to leave in front), --no-launch, --force, --take-over.",
        offenders.join(" / "),
        if offenders.len() == 1 {
            "it is"
        } else {
            "they are"
        },
    ))
}

#[cfg(test)]
mod platform_from_device {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    // The platform used to be an argument that defaulted to iOS,
    // unrelated to the device you named — so `smix run --device
    // emulator-5560` sent its launchApp to simctl and got
    // `Invalid device: emulator-5560`. The device already says which
    // platform it is; the run should read it there, and only fall back
    // to an explicit --platform, never to a guess.

    #[test]
    fn an_explicit_platform_wins() {
        assert_eq!(
            resolve_run_platform(Some(RunPlatform::Android), Some(DeviceKind::Simulator)).unwrap(),
            RunPlatform::Android,
            "--platform is the override for a device the registry cannot classify"
        );
    }

    #[test]
    fn an_emulator_is_android_without_being_told() {
        for k in [DeviceKind::Emulator, DeviceKind::PhysicalAndroid] {
            assert_eq!(
                resolve_run_platform(None, Some(k)).unwrap(),
                RunPlatform::Android,
                "{k:?}"
            );
        }
    }

    #[test]
    fn a_simulator_is_ios_without_being_told() {
        for k in [DeviceKind::Simulator, DeviceKind::PhysicalIos] {
            assert_eq!(
                resolve_run_platform(None, Some(k)).unwrap(),
                RunPlatform::Ios,
                "{k:?}"
            );
        }
    }

    /// The bug was defaulting to iOS when nothing said otherwise. An
    /// unregistered bare name has no kind, and guessing is how an
    /// Android flow reached simctl. Refuse and name the two ways out.
    #[test]
    fn an_unclassifiable_device_refuses_rather_than_guessing() {
        let err = resolve_run_platform(None, None).unwrap_err();
        assert!(
            err.contains("--platform"),
            "the error must name the override: {err}"
        );
        assert!(
            err.to_lowercase().contains("register"),
            "and the durable fix: {err}"
        );
    }
}

#[cfg(test)]
mod phone_screenshot_routing {
    use super::{PhoneScreenshotRoute, phone_screenshot_route};

    // Which tool takes a phone's picture is decided by what the phone
    // says it offers, not by trying one and falling back to the other.
    #[test]
    fn a_phone_that_offers_capture_is_asked_itself() {
        assert_eq!(
            phone_screenshot_route(Some(true)),
            PhoneScreenshotRoute::Devicectl
        );
    }

    // Xcode <= 26's devicectl lists no such capability, and there the
    // runner's XCUIScreen is the only way a phone is seen.
    #[test]
    fn a_phone_that_does_not_is_seen_through_the_runner() {
        assert_eq!(
            phone_screenshot_route(Some(false)),
            PhoneScreenshotRoute::Runner
        );
    }

    // devicectl could not be asked, or does not list the phone: nothing
    // was learned about capture, and the runner is the route that needs
    // nothing from devicectl.
    #[test]
    fn a_phone_devicectl_cannot_speak_for_is_seen_through_the_runner() {
        assert_eq!(phone_screenshot_route(None), PhoneScreenshotRoute::Runner);
    }
}

#[cfg(test)]
mod dial_entrance {
    use super::*;

    /// A device this machine has not registered is driven as the caller
    /// says, the way `smix run --platform` drives it — a consumer's fresh
    /// machine knew none of its emulators, and `wait-for` had no way to say.
    #[test]
    fn a_platform_said_outright_drives_an_unregistered_device() {
        let (port, plat) = runner_dial_target(
            Some(28999),
            Some("emulator-5998"),
            Some(RunPlatform::Android),
        )
        .unwrap();
        assert_eq!(port, 28999);
        assert_eq!(plat, smix_driver::Platform::Android);
    }
}

#[cfg(test)]
mod device_power {
    use super::*;
    use smix_simctl::registry::DeviceKind;

    // Turning a device on and off was an Apple-only idea here, and an
    // Android emulator therefore had no way to be started *by smix* —
    // so no way to be recorded as started. Every ownership question
    // above this rests on the one fact nobody could write down: who
    // turned this device on. Measured cost over one day: another person
    // driving smix on this machine took a release's emulator out from
    // under it a dozen times, and two release gates picked their device
    // instead of ours. Neither side could tell, because neither side
    // could ask.

    fn kinds(action: &SimAction) -> Vec<DeviceKind> {
        sim_verb_supports(action).expect("this verb acts on a device")
    }

    fn boot() -> SimAction {
        SimAction::Boot {
            device: String::new(),
            cold: false,
            no_window: false,
            window: false,
            wait: 0,
            unlock_pin: None,
        }
    }

    fn shutdown() -> SimAction {
        SimAction::Shutdown {
            device: String::new(),
        }
    }

    #[test]
    fn booting_and_stopping_reach_emulators() {
        for action in [boot(), shutdown()] {
            let k = kinds(&action);
            assert!(
                k.contains(&DeviceKind::Emulator),
                "an emulator cannot be powered by smix, so nothing can record who did: {k:?}"
            );
            assert!(
                k.contains(&DeviceKind::Simulator),
                "the iOS path must survive the widening: {k:?}"
            );
        }
    }

    /// The half that goes quietly wrong if only the first is written.
    /// Widening a set is one edit from widening it too far, and a phone
    /// powered off by a release gate is not recovered by re-running the
    /// gate.
    #[test]
    fn no_physical_device_is_powered_here() {
        for action in [boot(), shutdown()] {
            let k = kinds(&action);
            for forbidden in [DeviceKind::PhysicalIos, DeviceKind::PhysicalAndroid] {
                assert!(
                    !k.contains(&forbidden),
                    "this path claims to reach {forbidden:?} — section 9 #1 does not put \
                     a physical device's power state on it"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UDID: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";

    #[test]
    fn a_device_ref_is_classed_by_the_registry_then_by_shape() {
        use smix_simctl::registry::{DeviceKind, RegisteredSim};
        let mut reg = SimRegistry::default();
        reg.insert(
            "phone",
            RegisteredSim {
                device_name: "a phone".into(),
                kind: DeviceKind::PhysicalIos,
                destructive_opt_in: false,
                udid: "00008120-000000000000000E".into(),
                runtime: String::new(),
                device_type: String::new(),
                avd_name: None,
                locale: None,
                runner_port: None,
            },
        );
        // Registered wins over shape: that is the whole ordering.
        assert_eq!(
            classify_device(&reg, "00008120-000000000000000E"),
            DeviceKind::PhysicalIos
        );
        // Unregistered and emulator-shaped: adb names these, so the
        // shape is a fact rather than a heuristic.
        assert_eq!(classify_device(&reg, "emulator-5554"), DeviceKind::Emulator);
        // Unregistered and not emulator-shaped. Falling back to
        // Simulator is a consequence of C15, not a guess: a raw
        // identifier only gets past `resolve_device` when the platform
        // itself claims it, and the emulator case was just handled.
        assert_eq!(classify_device(&reg, UDID), DeviceKind::Simulator);
        // The uppercase spelling is not what adb answers to, so it is
        // not an emulator serial.
        assert_eq!(
            classify_device(&reg, "EMULATOR-5554"),
            DeviceKind::Simulator
        );
    }

    /// A device you can register and drive, you can also load.
    ///
    /// v4.0 made a physical Android device registrable, addressable and
    /// drivable, and left it impossible to put an app on: `Install`
    /// routed to simctl alone, while `smix-adb` had carried the call
    /// that does it the whole time. The device guard refuses the bare
    /// form and names smix as the way through, so the two pointed at
    /// each other — and a consumer moved all eight copies of that guard
    /// aside to get a build onto a phone.
    ///
    /// Shape only: `sim_verb_supports` reads nothing but its argument. A
    /// test that consulted the registry would pass or fail on whatever
    /// this machine happens to have registered, which is how the
    /// classification test went red the day device records moved.
    #[test]
    fn payload_verbs_reach_android() {
        use smix_simctl::registry::DeviceKind::{
            Emulator, PhysicalAndroid, PhysicalIos, Simulator,
        };
        let install = sim_verb_supports(&SimAction::Install {
            device: String::new(),
            app_path: std::path::PathBuf::new(),
        })
        .expect("install takes a device");
        assert!(install.contains(&Emulator), "install: {install:?}");
        assert!(install.contains(&PhysicalAndroid), "install: {install:?}");
        assert!(install.contains(&Simulator), "install: {install:?}");
        // A registered iPhone too, since `DevicectlClient::install` was
        // wired: the CLI refused it for a while afterwards because it
        // kept its own list of where each verb worked, and that list
        // still said what had been true before.
        assert!(
            install.contains(&PhysicalIos),
            "install refuses a registered iPhone and devicectl installs on one: {install:?}"
        );

        let uninstall = sim_verb_supports(&SimAction::Uninstall {
            device: String::new(),
            bundle_id: String::new(),
        })
        .expect("uninstall takes a device");
        for kind in [Simulator, PhysicalIos, Emulator, PhysicalAndroid] {
            assert!(
                uninstall.contains(&kind),
                "uninstall dropped {kind:?}: {uninstall:?}"
            );
        }
    }

    /// The five verbs that arrange or read a handset, and the kinds of
    /// device each one reaches.
    ///
    /// Shape only, for the same reason as the test above: this reads
    /// nothing but its argument.
    #[test]
    fn arranging_verbs_reach_the_kinds_that_have_a_path() {
        use smix_simctl::registry::DeviceKind;
        use smix_simctl::registry::DeviceKind::{
            Emulator, PhysicalAndroid, PhysicalIos, Simulator,
        };

        let android_only: Vec<(&str, Option<Vec<DeviceKind>>)> = vec![
            (
                "wake",
                sim_verb_supports(&SimAction::Wake {
                    device: String::new(),
                }),
            ),
            (
                "stay-awake",
                sim_verb_supports(&SimAction::StayAwake {
                    device: String::new(),
                    state: true,
                }),
            ),
            (
                "frontmost",
                sim_verb_supports(&SimAction::Frontmost {
                    device: String::new(),
                    json: false,
                }),
            ),
        ];
        for (name, kinds) in android_only {
            let kinds = kinds.unwrap_or_else(|| panic!("{name} takes a device"));
            assert!(kinds.contains(&Emulator), "{name}: {kinds:?}");
            assert!(kinds.contains(&PhysicalAndroid), "{name}: {kinds:?}");
            // Neither simctl nor devicectl has a verb for any of these,
            // and claiming one would attempt a capability that is not
            // there instead of saying so (§9 #1 ③).
            assert!(
                !kinds.contains(&Simulator),
                "{name} claims a simulator: {kinds:?}"
            );
            assert!(
                !kinds.contains(&PhysicalIos),
                "{name} claims a physical iPhone: {kinds:?}"
            );
        }

        // A simulator's crash reports are on this machine and name it; a
        // phone's stay on the phone.
        let crashes = sim_verb_supports(&SimAction::Crashes {
            device: String::new(),
            app: None,
            json: false,
        })
        .expect("crashes takes a device");
        for kind in [Emulator, PhysicalAndroid, Simulator] {
            assert!(crashes.contains(&kind), "crashes on {kind:?}: {crashes:?}");
        }
        assert!(
            !crashes.contains(&PhysicalIos),
            "crashes on a phone: {crashes:?}"
        );

        // The odd one out: a simulator answers this through
        // `simctl privacy`, and only a physical iPhone refuses.
        let permission =
            sim_verb_supports(&SimAction::Permission(permission_cmd::PermissionArgs {
                device: String::new(),
                bundle_id: String::new(),
                permission: String::new(),
                action: Some(smix_sdk::PermissionAction::Grant),
            }))
            .expect("permission takes a device");
        for kind in [Simulator, Emulator, PhysicalAndroid] {
            assert!(permission.contains(&kind), "permission dropped {kind:?}");
        }
        assert!(
            !permission.contains(&PhysicalIos),
            "a device's TCC grants are its owner's: {permission:?}"
        );
    }

    /// Each of the five points at the row of the platform table that
    /// carries its refusal.
    ///
    /// Without this they fall to the generic sentence, which says the
    /// command runs through simctl — false for all five, and the kind of
    /// true-looking wrong answer a caller acts on.
    #[test]
    fn arranging_verbs_take_their_refusal_from_the_table() {
        use smix_sdk::device_control::availability;
        use smix_simctl::registry::DeviceKind::Simulator;

        let pairs = [
            (
                table_action_of(&SimAction::Wake {
                    device: String::new(),
                }),
                "wake",
            ),
            (
                table_action_of(&SimAction::StayAwake {
                    device: String::new(),
                    state: false,
                }),
                "set_stay_awake",
            ),
            (
                table_action_of(&SimAction::Permission(permission_cmd::PermissionArgs {
                    device: String::new(),
                    bundle_id: String::new(),
                    permission: String::new(),
                    action: Some(smix_sdk::PermissionAction::Grant),
                })),
                "set_permission",
            ),
            (
                table_action_of(&SimAction::Frontmost {
                    device: String::new(),
                    json: false,
                }),
                "frontmost_app",
            ),
            (
                table_action_of(&SimAction::Crashes {
                    device: String::new(),
                    app: None,
                    json: false,
                }),
                "crash_reports",
            ),
        ];
        for (mapped, expected) in pairs {
            assert_eq!(mapped, Some(expected), "verb does not name its table row");
            // And the row is real: a name the table has never heard of
            // would map cleanly here and produce nothing to print.
            assert!(
                availability(expected, Simulator).is_some(),
                "{expected} is not a row in the platform table"
            );
        }
    }

    /// Every `smix sim` verb, one of each, for the reconciliations below.
    ///
    /// Hand-written and therefore the kind of copy that goes stale — so
    /// the test underneath it checks the list against the command tree
    /// clap builds from the enum itself. A verb that leaves this list
    /// takes its reconciliation with it, silently, which is exactly the
    /// failure the reconciliation exists to catch.
    fn every_sim_action() -> Vec<(&'static str, SimAction)> {
        let d = String::new;
        vec![
            (
                "list",
                SimAction::List {
                    json: false,
                    registered: false,
                },
            ),
            (
                "register",
                SimAction::Register {
                    alias: d(),
                    udid: d(),
                    locale: None,
                    runner_port: None,
                    kind: DeviceKindArg::Simulator,
                    name: None,
                    avd: None,
                },
            ),
            (
                "resolve",
                SimAction::Resolve {
                    device: d(),
                    json: false,
                },
            ),
            (
                "migrate",
                SimAction::Migrate {
                    dry_run: false,
                    from: Vec::new(),
                },
            ),
            ("unregister", SimAction::Unregister { alias: d() }),
            (
                "allow-destructive",
                SimAction::AllowDestructive { device: d() },
            ),
            (
                "boot",
                SimAction::Boot {
                    device: d(),
                    cold: false,
                    no_window: false,
                    window: false,
                    wait: 0,
                    unlock_pin: None,
                },
            ),
            ("shutdown", SimAction::Shutdown { device: d() }),
            ("erase", SimAction::Erase { device: d() }),
            ("repair", SimAction::Repair { device: d() }),
            (
                "screenshot",
                SimAction::Screenshot {
                    device: d(),
                    out: std::path::PathBuf::new(),
                    runner_port: None,
                },
            ),
            (
                "posture",
                SimAction::Posture {
                    device: d(),
                    posture: smix_simctl::posture::Posture::Open,
                },
            ),
            (
                "launch",
                SimAction::Launch {
                    device: d(),
                    bundle_id: d(),
                    child_env: Vec::new(),
                    launch_args: Vec::new(),
                },
            ),
            (
                "terminate",
                SimAction::Terminate(terminate_cmd::TerminateArgs {
                    device: d(),
                    bundle_id: d(),
                    reclaim: false,
                }),
            ),
            (
                "install",
                SimAction::Install {
                    device: d(),
                    app_path: std::path::PathBuf::new(),
                },
            ),
            (
                "uninstall",
                SimAction::Uninstall {
                    device: d(),
                    bundle_id: d(),
                },
            ),
            (
                "clear-data",
                SimAction::ClearData(app_data_cmd::ClearDataArgs {
                    device: d(),
                    bundle_id: d(),
                }),
            ),
            (
                "openurl",
                SimAction::Openurl {
                    device: d(),
                    url: d(),
                },
            ),
            (
                "appearance",
                SimAction::Appearance(appearance_cmd::AppearanceArgs {
                    device: d(),
                    mode: smix_simctl::Appearance::Light,
                }),
            ),
            (
                "accessibility",
                SimAction::Accessibility(accessibility_cmd::AccessibilityArgs {
                    device: d(),
                    screen_reader: None,
                    switch_control: None,
                    reduce_motion: None,
                    reduce_transparency: None,
                    bold_text: None,
                    increase_contrast: None,
                    text_size: None,
                    json: false,
                }),
            ),
            (
                "settings",
                SimAction::Settings(settings_cmd::SettingsArgs {
                    device: Some(d()),
                    set: Vec::new(),
                    app: None,
                    relaunch: false,
                    default: false,
                    list: false,
                    json: false,
                }),
            ),
            (
                "create",
                SimAction::Create(sim_create::CreateArgs {
                    ios: false,
                    android: true,
                    image: Some(d()),
                    profile: d(),
                    runtime: None,
                    name: d(),
                }),
            ),
            ("delete", SimAction::Delete { device: d() }),
            (
                "log",
                SimAction::Log(sim_log::LogArgs {
                    device: d(),
                    app: None,
                    since: None,
                    grep: None,
                    level: None,
                    follow: false,
                    timeout: None,
                }),
            ),
            (
                "split",
                SimAction::Split(sim_split::SplitArgs {
                    device: d(),
                    primary: None,
                    secondary: None,
                    ratio: None,
                    exit: true,
                    keep: None,
                }),
            ),
            (
                "navigation",
                SimAction::Navigation(navigation_cmd::NavigationArgs {
                    device: d(),
                    mode: None,
                }),
            ),
            (
                "orientation",
                SimAction::Orientation(orientation_cmd::OrientationArgs {
                    device: d(),
                    orientation: smix_driver::Orientation::Portrait,
                    port: None,
                }),
            ),
            ("keychain-reset", SimAction::KeychainReset { device: d() }),
            (
                "budget",
                SimAction::Budget(budget_cmd::BudgetArgs {
                    need: Vec::new(),
                    device: None,
                    wait: 0,
                }),
            ),
            (
                "locale",
                SimAction::Locale(locale_cmd::LocaleArgs {
                    device: d(),
                    lang: d(),
                    reboot: false,
                }),
            ),
            (
                "push",
                SimAction::Push(push_cmd::PushArgs {
                    device: d(),
                    bundle: d(),
                    payload: d(),
                }),
            ),
            ("lock", SimAction::Lock(lock_cmd::LockArgs { device: d() })),
            (
                "notification",
                SimAction::Notification(notification_cmd::NotificationArgs {
                    action: notification_cmd::NotificationAction::List {
                        device: d(),
                        bundle: d(),
                        json: false,
                    },
                }),
            ),
            (
                "keyboard",
                SimAction::Keyboard(keyboard_cmd::KeyboardArgs {
                    device: d(),
                    keys: vec![],
                    full_access: None,
                    reboot: false,
                }),
            ),
            (
                "exec",
                SimAction::Exec {
                    device: d(),
                    verb: d(),
                    args: Vec::new(),
                },
            ),
            (
                "reverse",
                SimAction::Reverse {
                    device: d(),
                    port: 0,
                    to: None,
                    remove: false,
                },
            ),
            ("wake", SimAction::Wake { device: d() }),
            (
                "stay-awake",
                SimAction::StayAwake {
                    device: d(),
                    state: false,
                },
            ),
            (
                "permission",
                SimAction::Permission(permission_cmd::PermissionArgs {
                    device: d(),
                    bundle_id: d(),
                    permission: d(),
                    action: Some(smix_sdk::PermissionAction::Grant),
                }),
            ),
            (
                "frontmost",
                SimAction::Frontmost {
                    device: d(),
                    json: false,
                },
            ),
            (
                "crashes",
                SimAction::Crashes {
                    device: d(),
                    app: None,
                    json: false,
                },
            ),
        ]
    }

    /// One verb out of the list above, by the name clap knows it by.
    fn sim_verb(want: &str) -> SimAction {
        every_sim_action()
            .into_iter()
            .find(|(n, _)| *n == want)
            .map(|(_, a)| a)
            .unwrap_or_else(|| panic!("no `smix sim {want}`"))
    }

    /// The kinds of device a verb reaches. Panics for the verbs that
    /// take no device, which the callers below never ask about.
    fn verb_kinds(action: &SimAction) -> Vec<smix_simctl::registry::DeviceKind> {
        sim_verb_supports(action)
            .expect("this verb acts on a device")
            .to_vec()
    }

    /// The list above names every `sim` subcommand and no others.
    ///
    /// Read off the clap tree, which is generated from the enum, so the
    /// two cannot drift: adding a verb and forgetting to list it here
    /// fails, and so does listing one that no longer exists.
    #[test]
    fn the_enumeration_of_sim_verbs_matches_the_command_tree() {
        use clap::CommandFactory;
        use std::collections::BTreeSet;

        let cmd = Cli::command();
        let sim = cmd
            .get_subcommands()
            .find(|c| c.get_name() == "sim")
            .expect("smix sim exists");
        let from_clap: BTreeSet<&str> =
            sim.get_subcommands().map(clap::Command::get_name).collect();
        let listed: BTreeSet<&str> = every_sim_action().iter().map(|(n, _)| *n).collect();
        assert_eq!(
            listed, from_clap,
            "the hand-written verb list and the command tree disagree"
        );
    }

    /// A verb the platform table answers for supports exactly what the
    /// table says works — not a kind more, not a kind less.
    ///
    /// The CLI used to keep its own list of which devices each verb
    /// reached, and by 10.2 the two had drifted in five places, every
    /// one of them the CLI refusing something the backend carries out:
    /// `launch`, `terminate` and `openurl` were simulator-only while
    /// `AndroidDeviceControl` ran all three through `am`; `install`
    /// excluded a physical iPhone whose `DevicectlClient::install` had
    /// been wired since 10.2; `keychain-reset` claimed a phone the table
    /// refuses. A consumer met the first of those and read its refusal
    /// as a report that something had broken.
    ///
    /// Equality rather than containment: a CLI that claimed a kind the
    /// table refuses would reach a backend with nothing behind it.
    #[test]
    fn a_verb_the_table_answers_for_supports_exactly_what_the_table_says() {
        use smix_sdk::device_control::{Availability, availability};
        use smix_simctl::registry::DeviceKind;

        let mut reconciled = 0;
        for (name, action) in every_sim_action() {
            let Some(table_action) = table_action_of(&action) else {
                continue;
            };
            reconciled += 1;
            let claimed = sim_verb_supports(&action)
                .unwrap_or_else(|| panic!("{name} names a table row but takes no device"));
            // Both sides in `DeviceKind::ALL` order, so the comparison
            // is about membership and never about the order a list was
            // written in.
            let supported: Vec<_> = DeviceKind::ALL
                .iter()
                .copied()
                .filter(|k| claimed.contains(k))
                .collect();
            let works: Vec<_> = DeviceKind::ALL
                .iter()
                .copied()
                .filter(|k| availability(table_action, *k) == Some(Availability::Works))
                .collect();
            assert_eq!(
                supported, works,
                "`smix sim {name}` and the platform table disagree about {table_action}"
            );
        }
        // Exact, so that a verb quietly dropping out of the table's
        // answer shows up here rather than in a consumer's refusal.
        assert_eq!(
            reconciled, 14,
            "the number of verbs answered by the platform table changed"
        );
    }

    /// The four the consumer round found refused while the backend
    /// carried them out.
    #[test]
    fn the_verbs_the_backend_carries_out_are_not_refused() {
        use smix_simctl::registry::DeviceKind::{Emulator, PhysicalAndroid, PhysicalIos};

        for verb in ["launch", "openurl"] {
            let kinds = verb_kinds(&sim_verb(verb));
            for kind in [Emulator, PhysicalAndroid, PhysicalIos] {
                assert!(
                    kinds.contains(&kind),
                    "`smix sim {verb}` refuses {kind:?} and the backend does it: {kinds:?}"
                );
            }
        }

        let terminate = verb_kinds(&sim_verb("terminate"));
        for kind in [Emulator, PhysicalAndroid] {
            assert!(
                terminate.contains(&kind),
                "terminate refuses {kind:?} and `am force-stop` does it: {terminate:?}"
            );
        }
        assert!(
            !terminate.contains(&PhysicalIos),
            "devicectl stops by pid and cannot find one from a bundle id: {terminate:?}"
        );

        assert!(
            verb_kinds(&sim_verb("install")).contains(&PhysicalIos),
            "install refuses a registered iPhone, and DevicectlClient::install is wired"
        );
    }

    /// A verb with no row in the platform table refuses in its own
    /// words.
    ///
    /// The sentence these used to share said the command runs through
    /// simctl. True of the six that do; false of every verb that does
    /// not, and it was the false half a consumer read.
    #[test]
    fn a_verb_the_table_cannot_answer_for_refuses_without_claiming_simctl() {
        for verb in ["erase", "keyboard", "exec"] {
            let action = sim_verb(verb);
            assert!(
                table_action_of(&action).is_none(),
                "{verb} has a table row now — reconcile it instead"
            );
            let said = refusal_for(
                &action,
                "emulator-5554",
                smix_simctl::registry::DeviceKind::Emulator,
            );
            assert!(
                !said.contains("runs through simctl"),
                "`smix sim {verb}` still claims simctl: {said}"
            );
            assert!(
                said.contains("iOS Simulator"),
                "`smix sim {verb}` does not say where it does work: {said}"
            );
            assert!(
                !said.contains("Android lifecycle goes through adb"),
                "a refusal carrying advice about another verb entirely: {said}"
            );
        }
    }

    /// `on` and `off`, and nothing else. A value nobody recognises must
    /// not fall through to a default — `stay-awake maybe` turning it off
    /// is the shape this rejects.
    #[test]
    fn stay_awake_takes_on_or_off_and_says_so() {
        assert_eq!(parse_on_off("on"), Ok(true));
        assert_eq!(parse_on_off("OFF"), Ok(false));
        let err = parse_on_off("maybe").expect_err("maybe is not a state");
        assert!(err.contains("on"), "{err}");
        assert!(err.contains("off"), "{err}");
        assert!(err.contains("maybe"), "says what it could not read: {err}");
    }

    #[test]
    fn sim_list_asks_an_emulator_and_a_registered_phone_and_no_other_device() {
        assert!(
            may_ask_release("emulator-5554", false),
            "an emulator is ours to read"
        );
        assert!(
            may_ask_release("R5CT10ABCDE", true),
            "a registered phone was offered to smix"
        );
        assert!(
            !may_ask_release("R5CT10ABCDE", false),
            "an attached phone nobody registered is listed from adb's own line and not addressed (§9#1)"
        );
    }

    #[test]
    fn adb_devices_output_parses_to_serial_state_and_model() {
        let out = "List of devices attached\n\
                   emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:1\n\
                   R5CT10ABCDE            unauthorized usb:337641472X transport_id:2\n\
                   \n";
        let got = parse_adb_devices(out);
        assert_eq!(
            got,
            vec![
                (
                    "emulator-5554".to_string(),
                    "device".to_string(),
                    "sdk_gphone64_arm64".to_string()
                ),
                (
                    "R5CT10ABCDE".to_string(),
                    "unauthorized".to_string(),
                    String::new()
                ),
            ]
        );
    }

    #[test]
    fn a_literal_slot_is_not_asked_who_it_is() {
        // The alias path is where P1 lives: "where is my device" has to
        // be answered by identity. A caller who typed the port named the
        // port, and refusing their literal because some row mentions it
        // would make `--device emulator-5556` unusable.
        assert!(alias_needs_identity_check("sim-smix-android-01"));
        assert!(alias_needs_identity_check("phone-s22"));
        assert!(!alias_needs_identity_check("emulator-5556"));
        assert!(!alias_needs_identity_check(
            "5D087114-ECB3-443C-8DDB-40EEF9CFB90C"
        ));
    }

    #[test]
    fn adb_knows_answers_from_adbs_own_list() {
        // A serial of a shape nothing answers to. This half runs
        // everywhere, including machines with no adb at all — a missing
        // binary is truthfully "no such device".
        assert!(!adb_knows("NOSUCHSERIAL0001"));

        // The other half needs hardware, so it asserts only when there
        // is some: every serial adb reports as `device` must come back
        // true. Skipping quietly would leave a function that returns
        // `false` for everything looking exactly as healthy as one that
        // works.
        let Ok(out) = std::process::Command::new(&smix_adb::adb_path().0)
            .arg("devices")
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let listed: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .filter(|(_, state)| state.trim() == "device")
            .map(|(serial, _)| serial.to_string())
            .collect();
        for serial in listed {
            assert!(
                adb_knows(&serial),
                "adb lists {serial} as a device but adb_knows says no"
            );
        }
    }

    // tail_lines behavior lock-ins. Small chunk
    // reads deliberately (not just 1 huge chunk) so the "read
    // backward in 8 KB chunks" logic is exercised for files smaller,
    // equal, and larger than one chunk.

    #[test]
    fn tail_lines_returns_last_n_when_file_larger_than_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.log");
        let content = (0..5000)
            .map(|i| format!("line-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, format!("{content}\n")).unwrap();
        let tail = tail_lines(&path, 3).unwrap();
        assert_eq!(tail, vec!["line-4997", "line-4998", "line-4999"]);
    }

    #[test]
    fn tail_lines_returns_all_when_file_smaller_than_n() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.log");
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let tail = tail_lines(&path, 10).unwrap();
        assert_eq!(tail, vec!["one", "two", "three"]);
    }

    #[test]
    fn tail_lines_handles_no_trailing_newline() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("noeol.log");
        std::fs::write(&path, "alpha\nbeta").unwrap();
        let tail = tail_lines(&path, 5).unwrap();
        assert_eq!(tail, vec!["alpha", "beta"]);
    }

    #[test]
    fn tail_lines_returns_empty_for_zero_n() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("any.log");
        std::fs::write(&path, "content\n").unwrap();
        assert!(tail_lines(&path, 0).unwrap().is_empty());
    }

    #[test]
    fn tail_lines_returns_empty_for_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.log");
        std::fs::write(&path, b"").unwrap();
        assert!(tail_lines(&path, 100).unwrap().is_empty());
    }

    #[test]
    fn tail_lines_survives_utf8_split_across_chunk_boundary() {
        // Craft a file where a multibyte utf-8 sequence straddles our
        // 8192-byte chunk boundary. Uses "😀" (4 bytes) placed at
        // offsets that land on the boundary. String::from_utf8_lossy
        // must produce a valid string even if one chunk has partial
        // bytes.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("utf8.log");
        // 8189 bytes of ASCII + one 😀 (4 bytes) so the 😀 starts at
        // offset 8189 = the first chunk read covers bytes 0..8192,
        // which cuts the emoji in half.
        let prefix = "a".repeat(8189);
        let content = format!("{prefix}😀\ntail-line\n");
        std::fs::write(&path, content).unwrap();
        let tail = tail_lines(&path, 1).unwrap();
        assert_eq!(tail, vec!["tail-line"]);
    }

    #[test]
    fn authoring_propose_parses_flow_bundle_out() {
        let cli = Cli::try_parse_from([
            "smix",
            "authoring",
            "propose",
            "corrupt.yaml",
            "--bundle",
            "bundle-dir",
            "-o",
            "amended.yaml",
        ])
        .unwrap();
        let Cmd::Authoring {
            action:
                AuthoringAction::Propose {
                    flow,
                    bundle,
                    output,
                },
        } = cli.cmd
        else {
            panic!("expected authoring propose")
        };
        assert_eq!(flow, std::path::PathBuf::from("corrupt.yaml"));
        assert_eq!(bundle, std::path::PathBuf::from("bundle-dir"));
        assert_eq!(output, std::path::PathBuf::from("amended.yaml"));
    }

    #[test]
    fn exec_parses_hyphen_args_verbatim() {
        let cli = Cli::try_parse_from([
            "smix",
            "sim",
            "exec",
            "02",
            "status_bar",
            "override",
            "--time",
            "9:41",
        ])
        .unwrap();
        let Cmd::Sim {
            action: SimAction::Exec { device, verb, args },
        } = cli.cmd
        else {
            panic!("expected sim exec");
        };
        assert_eq!(device, "02");
        assert_eq!(verb, "status_bar");
        assert_eq!(args, ["override", "--time", "9:41"]);
    }

    /// The mistake that produced an opaque OSStatus -50.
    #[test]
    fn a_second_device_argument_is_named_as_the_mistake() {
        let complaint = exec_arity_complaint(
            "openurl",
            &[
                "74CAF762-06F0-4687-9D29-E737A435AEAF".to_string(),
                "insight://x".to_string(),
            ],
        )
        .expect("a udid passed to openurl is always a mistake");
        assert!(
            complaint.contains("takes no device argument"),
            "{complaint}"
        );
        assert!(
            complaint.contains("smix sim exec <ALIAS> openurl insight://x"),
            "it has to show the corrected command: {complaint}"
        );
    }

    /// A verb this does not know about is passed straight through.
    ///
    /// Guessing at arity for every verb would refuse the ones nobody
    /// thought about, and those are what a passthrough is for.
    #[test]
    fn an_unknown_verb_is_not_second_guessed() {
        assert!(
            exec_arity_complaint(
                "spawn",
                &["74CAF762-06F0-4687-9D29-E737A435AEAF".to_string()]
            )
            .is_none()
        );
    }

    #[test]
    fn an_ordinary_call_is_not_complained_about() {
        assert!(exec_arity_complaint("openurl", &["insight://x".to_string()]).is_none());
    }

    #[test]
    fn exec_argv_injects_udid_after_verb() {
        let argv = exec_argv(
            "push",
            UDID,
            &["com.example.app".into(), "payload.json".into()],
        );
        assert_eq!(argv, ["push", UDID, "com.example.app", "payload.json"]);
    }

    #[test]
    fn exec_argv_substitutes_placeholder_instead_of_injecting() {
        let argv = exec_argv(
            "spawn",
            UDID,
            &[
                "-s".into(),
                "{udid}".into(),
                "launchctl".into(),
                "list".into(),
            ],
        );
        assert_eq!(argv, ["spawn", "-s", UDID, "launchctl", "list"]);
    }

    // `--child-env KEY=VAL` repeatable flag on `sim launch` composes
    // `SIMCTL_CHILD_*` envp at dispatch time.
    #[test]
    fn sim_launch_parses_repeated_child_env_flags() {
        let cli = Cli::try_parse_from([
            "smix",
            "sim",
            "launch",
            "02",
            "com.example.app",
            "--child-env",
            "SMIX_PERF_RECEIVER_URL=http://127.0.0.1:9999",
            "--child-env",
            "LAUNCH_FORCE_PUSH=true",
        ])
        .expect("parse sim launch with --child-env x2");
        let Cmd::Sim {
            action:
                SimAction::Launch {
                    device,
                    bundle_id,
                    child_env,
                    launch_args,
                },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert_eq!(device, "02");
        assert_eq!(bundle_id, "com.example.app");
        assert_eq!(
            child_env,
            vec![
                (
                    "SMIX_PERF_RECEIVER_URL".to_string(),
                    "http://127.0.0.1:9999".to_string(),
                ),
                ("LAUNCH_FORCE_PUSH".to_string(), "true".to_string()),
            ]
        );
        assert!(launch_args.is_empty());
    }

    // Trailing launch arguments after `--` go to simctl as
    // `xcrun simctl launch ... -- <args>`; ProcessInfo.arguments reads
    // them. Mirrors maestro yaml launchApp.arguments.
    #[test]
    fn sim_launch_parses_trailing_launch_args_after_double_dash() {
        let cli = Cli::try_parse_from([
            "smix",
            "sim",
            "launch",
            "02",
            "com.example.app",
            "--child-env",
            "K=V",
            "--",
            "-uitestV2Root",
            "YES",
        ])
        .expect("parse trailing args");
        let Cmd::Sim {
            action:
                SimAction::Launch {
                    launch_args,
                    child_env,
                    ..
                },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert_eq!(launch_args, vec!["-uitestV2Root", "YES"]);
        assert_eq!(child_env.len(), 1);
    }

    #[test]
    fn sim_launch_without_child_env_yields_empty_vec() {
        let cli = Cli::try_parse_from(["smix", "sim", "launch", "02", "com.example.app"])
            .expect("parse bare launch");
        let Cmd::Sim {
            action: SimAction::Launch { child_env, .. },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert!(child_env.is_empty());
    }

    #[test]
    fn a_bare_key_naming_an_unset_variable_is_refused() {
        let err = Cli::try_parse_from([
            "smix",
            "sim",
            "launch",
            "02",
            "com.example.app",
            "--child-env",
            "SMIX_TEST_NEVER_SET_ANYWHERE",
        ])
        .expect_err("an unset variable has no value to take");
        let msg = format!("{err}");
        assert!(msg.contains("is not set"), "got: {msg}");
    }

    #[test]
    fn a_bare_key_takes_the_value_from_the_environment() {
        // PATH is set in every process that runs these tests
        let (k, v) = super::parse_kv_pair("PATH").expect("parse");
        assert_eq!(k, "PATH");
        assert_eq!(v, std::env::var("PATH").unwrap());
    }

    #[test]
    fn sim_launch_rejects_child_env_with_empty_key() {
        let err = Cli::try_parse_from([
            "smix",
            "sim",
            "launch",
            "02",
            "com.example.app",
            "--child-env",
            "=just_value",
        ])
        .expect_err("must reject empty KEY");
        let msg = format!("{err}");
        assert!(msg.contains("empty KEY"), "msg: {msg}");
    }

    #[test]
    fn parse_kv_pair_allows_equals_in_value() {
        let (k, v) = super::parse_kv_pair("URL=http://h:9999/p=q&r=s").expect("parse");
        assert_eq!(k, "URL");
        assert_eq!(v, "http://h:9999/p=q&r=s");
    }

    #[test]
    fn every_device_subcommand_accepts_alias_ref() {
        // Parse-level guarantee that the surface is alias-first: no
        // subcommand should reject a non-UDID device string at parse time.
        for argv in [
            vec!["smix", "sim", "boot", "02"],
            vec!["smix", "sim", "shutdown", "ios-17"],
            vec!["smix", "sim", "erase", "02"],
            vec!["smix", "sim", "screenshot", "02", "/tmp/x.png"],
            vec!["smix", "sim", "launch", "02", "com.example.app"],
            vec!["smix", "sim", "terminate", "02", "com.example.app"],
            vec!["smix", "sim", "install", "02", "/tmp/App.app"],
            vec!["smix", "sim", "uninstall", "02", "com.example.app"],
            vec!["smix", "sim", "clear-data", "02", "com.example.app"],
            vec!["smix", "sim", "openurl", "02", "https://example.com"],
            vec!["smix", "sim", "appearance", "02", "dark"],
            vec!["smix", "sim", "navigation", "emulator-5554"],
            vec!["smix", "sim", "keyboard", "02", "tab", "shift+tab", "space"],
            vec!["smix", "sim", "navigation", "emulator-5554", "three-button"],
            vec!["smix", "sim", "keychain-reset", "02"],
            vec![
                "smix",
                "sim",
                "permission",
                "02",
                "a.b",
                "notifications",
                "allow",
            ],
            vec![
                "smix",
                "sim",
                "push",
                "02",
                "--bundle",
                "a.b",
                "--payload",
                "-",
            ],
            vec!["smix", "sim", "lock", "02"],
            vec![
                "smix",
                "sim",
                "notification",
                "list",
                "02",
                "--bundle",
                "a.b",
            ],
            vec![
                "smix",
                "sim",
                "notification",
                "tap",
                "02",
                "--bundle",
                "a.b",
                "--title",
                "T",
            ],
            vec!["smix", "sim", "resolve", "02"],
        ] {
            Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("{argv:?} failed to parse: {e}"));
        }
    }

    #[test]
    fn android_runner_up_refuses_what_it_cannot_do() {
        assert!(reject_ios_only_up_flags(false, false).is_ok());

        for (project, supervise, expected) in [
            (true, false, "--runner-project"),
            (false, true, "--supervise"),
        ] {
            let err = reject_ios_only_up_flags(project, supervise)
                .expect_err("an iOS-only flag must be refused, not dropped");
            assert!(err.contains(expected), "{expected} unnamed in: {err}");
            assert!(
                err.contains("--bundle"),
                "the refusal must say what DOES work, and --bundle does now: {err}"
            );
        }
    }

    /// `--bundle` means the same on both platforms: the app `runner up`
    /// leaves in front. On Android it used to be refused as iOS-only, so
    /// a caller had nothing to say "and bring this app back" with.
    #[test]
    fn android_runner_up_takes_the_app_under_test() {
        let cli = Cli::try_parse_from([
            "smix",
            "runner",
            "up",
            "emulator-5554",
            "--platform",
            "android",
            "--bundle",
            "dev.smix.fixture",
            "--no-launch",
        ])
        .expect("--bundle and --no-launch parse for Android runner up");
        let Cmd::Runner {
            action: RunnerAction::Up {
                bundle, no_launch, ..
            },
        } = cli.cmd
        else {
            panic!("parsed as something other than runner up");
        };
        assert_eq!(bundle.as_deref(), Some("dev.smix.fixture"));
        assert!(no_launch);
    }

    #[test]
    fn every_dropped_flag_is_named_at_once() {
        // One flag per run would make a user re-run twice to discover two
        // problems.
        let err = reject_ios_only_up_flags(true, true).expect_err("both are iOS-only");
        for flag in ["--runner-project", "--supervise"] {
            assert!(err.contains(flag), "{flag} unnamed in: {err}");
        }
        assert!(err.contains("they are"), "plural form expected in: {err}");
    }
    /// The command tree is one clap can actually build.
    ///
    /// clap checks a long list of internal contradictions only when a
    /// command is built, which happens on the first real invocation —
    /// so a malformed argument is not a compile error and not a failing
    /// unit test, it is a panic in front of whoever ran `smix` next. A
    /// `bool` positional shipped exactly that way during 10.2: clap
    /// gives `bool` the flag treatment, a positional flag takes no
    /// value, and *every* subcommand panicked, not just the new one.
    ///
    /// `debug_assert()` is clap's own name for these checks. It costs a
    /// millisecond and covers every argument anyone adds after this.
    #[test]
    fn the_command_tree_is_one_clap_can_build() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    /// `--animations` exists on `smix run` and is off by default.
    ///
    /// The default is the whole change: a run quietens the device
    /// unless this is passed. Read off the clap tree rather than the
    /// help text, because the text is generated from the tree and
    /// checking it would be checking the rendering.
    #[test]
    fn the_animations_flag_is_off_by_default() {
        use clap::CommandFactory;
        let cli = Cli::command();
        let run = cli
            .get_subcommands()
            .find(|c| c.get_name() == "run")
            .expect("`smix run` still exists");
        let arg = run
            .get_arguments()
            .find(|a| a.get_id() == "animations")
            .expect("`smix run --animations` exists");
        assert_eq!(
            arg.get_default_values(),
            ["false"],
            "the flag stopped defaulting to false, so a run no longer \
             quietens the device unless asked"
        );
    }
}

#[cfg(test)]
mod resolution_shape_tests {
    use super::*;
    use smix_simctl::registry::{DeviceKind, RegisteredSim, Resolved, Source};

    fn emulator() -> RegisteredSim {
        RegisteredSim {
            device_name: "sim-smix-android-01".into(),
            kind: DeviceKind::Emulator,
            destructive_opt_in: false,
            udid: "emulator-5554".into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: Some("sim-smix-android-01".into()),
            locale: None,
            runner_port: None,
        }
    }

    /// The keys a harness reads instead of a registry file, with the book
    /// that answered — the thing a consumer lost an hour for want of.
    #[test]
    fn resolve_json_names_the_book_and_the_device() {
        let path = std::path::PathBuf::from("machine-dir/devices");
        let r = Resolved {
            id: "emulator-5556".into(),
            alias: "phone".into(),
            source: Source::Machine(path.clone()),
        };
        let sim = emulator();
        let v = resolution_json("phone", "emulator-5556", Some(&r), Some(&sim), &r.source);
        assert_eq!(v["ref"], "phone");
        assert_eq!(v["id"], "emulator-5556");
        assert_eq!(v["alias"], "phone");
        assert_eq!(v["source"]["kind"], "machine");
        assert_eq!(v["source"]["path"], "machine-dir/devices");
        assert_eq!(v["deviceKind"], "emulator");
        assert_eq!(v["avd"], "sim-smix-android-01");
    }

    #[test]
    fn the_stderr_line_says_which_book_answered() {
        let sim = emulator();
        let line = resolution_line(
            "phone",
            Some(&sim),
            &Source::Checkout("a-checkout/.smix/sims.json".into()),
        );
        assert!(
            line.contains("a-checkout/.smix/sims.json") && line.contains("legacy book"),
            "{line}"
        );
        assert!(line.contains("AVD `sim-smix-android-01`"), "{line}");
        let literal = resolution_line("emulator-5554", None, &Source::Literal);
        assert!(literal.contains("no registry was consulted"), "{literal}");
    }
}
