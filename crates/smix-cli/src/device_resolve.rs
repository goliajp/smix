//! From what a person typed after --device to the device it means: the registry first, then the shape of the reference, then adb.

use crate::CliError;
use crate::host;
use smix_simctl::registry;
use smix_simctl::registry::SimRegistry;
use std::path::PathBuf;

/// Whether a device reference is asking "where is my device" rather
/// than naming a slot outright.
///
/// A caller who types `emulator-5556` has named the slot; answering
/// their literal with a refusal because some row in some checkout also
/// mentions that port would make `--device emulator-5556` unusable. The
/// identity question belongs to the alias path, which is where P1 lives.
pub(crate) fn alias_needs_identity_check(device_ref: &str) -> bool {
    !registry::is_emulator_serial(device_ref) && !registry::is_udid(device_ref)
}

/// Where an emulator smix starts writes its console: one file per start,
/// in this machine's directory.
///
/// Per start and not per AVD, because the file that matters is the one
/// from the run that died, and a restart would overwrite it.
pub(crate) fn emulator_console_path(avd: &str) -> Result<std::path::PathBuf, CliError> {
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
pub(crate) fn free_console_serial() -> Result<String, CliError> {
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
pub(crate) fn emulator_alias_address(
    sim: &smix_simctl::registry::RegisteredSim,
) -> smix_simctl::registry::EmulatorAddress {
    host::host().emulator_address(sim)
}

/// What to say when an emulator alias cannot be turned into a device.
///
/// One wording, read by both the driving path and `sim boot`: they refuse
/// for the same two reasons, and two copies of a sentence drift.
pub(crate) fn emulator_address_refusal(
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
pub(crate) fn resolve_device(device_ref: &str) -> Result<String, CliError> {
    let addressed = address(device_ref)?;
    if addressed.alias.is_some() {
        note_if_unmigrated(host::host().registry(), device_ref);
    }
    Ok(addressed.id)
}

/// Which device `device_ref` is, refused when it may not be addressed;
/// an emulator alias running on another slot than it was registered on
/// says so.
pub(crate) fn address(device_ref: &str) -> Result<smix_target::Addressed, CliError> {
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
pub(crate) fn resolve_android_serial(device_ref: &str) -> Result<String, CliError> {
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
pub(crate) fn device_kind_of(device_ref: &str) -> smix_simctl::registry::DeviceKind {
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
pub(crate) fn classify_device(
    reg: &SimRegistry,
    device_ref: &str,
) -> smix_simctl::registry::DeviceKind {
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
pub(crate) fn adb_knows(serial: &str) -> bool {
    host::host().adb_knows(serial)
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
pub(crate) fn registry_path() -> Result<PathBuf, CliError> {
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
pub(crate) fn load_registry() -> smix_simctl::registry::MergedRegistry {
    host::host().registry().clone()
}

/// Say so when a device is recorded in a checkout and not on this machine.
///
/// A record only one tree holds is a record the next tree cannot act on.
pub(crate) fn note_if_unmigrated(view: &smix_simctl::registry::MergedRegistry, device_ref: &str) {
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
pub(crate) fn resolution_line(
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
pub(crate) fn resolution_json(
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
pub(crate) fn lookup_registered(device_ref: &str) -> Option<smix_simctl::registry::RegisteredSim> {
    host::host().registered(device_ref).cloned()
}

/// One Android device as `adb devices -l` reports it.
pub(crate) struct AndroidDevice {
    pub(crate) serial: String,
    pub(crate) state: String,
    pub(crate) model: String,
    pub(crate) release: String,
    pub(crate) registered: bool,
}

/// Parse `adb devices -l` output.
///
/// Split out from the call so the parsing is testable without a device:
/// the shape of that output is the only thing worth asserting, and it
/// is not worth an emulator to assert it.
pub(crate) fn parse_adb_devices(list: &str) -> Vec<(String, String, String)> {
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
pub(crate) fn may_ask_release(serial: &str, registered: bool) -> bool {
    registered || smix_simctl::registry::is_emulator_serial(serial)
}

/// Every Android device adb can see, with its OS release.
///
/// A machine with no adb has no Android devices, which is the truthful
/// answer rather than an error — the same way `simctl_knows` answers no
/// on a machine with no Xcode.
pub(crate) fn android_devices() -> Vec<AndroidDevice> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use smix_simctl::registry::SimRegistry;
    use smix_simctl::registry::{DeviceKind, RegisteredSim, Resolved, Source};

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
