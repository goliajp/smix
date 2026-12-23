//! The device a name leads to, whether this server drives its kind, and the
//! `App` built for it.

use smix_lease::NotAddressable;
use smix_sdk::App;
use smix_simctl::registry::{DeviceKind, EmulatorAddress};
use smix_target::TargetError;

/// The device a session is to drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its UDID or serial.
    pub id: String,
    /// What kind of device it is.
    pub kind: DeviceKind,
    /// The port its runner should be on.
    pub port: u16,
}

/// The device `name` is — its UDID or serial, or an alias or device name in
/// this machine's registry — and the port its runner should be on: `port` when
/// given, then `SMIX_RUNNER_PORT`, then the runner smix brought up on it,
/// then its registered `runnerPort`, then its platform's default. The same rules the CLI's
/// `--device` follows.
///
/// # Errors
///
/// Why the name leads to no device this server can drive, in words.
pub fn resolve_use(name: &str, port: Option<u16>) -> Result<Target, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let env_port = smix_target::env_port_here().map_err(|e| e.to_string())?;
    resolve_use_on(&smix_target::Host::open(&cwd), name, port, env_port)
}

/// [`resolve_use`] against a given host, with `SMIX_RUNNER_PORT` already read.
///
/// # Errors
///
/// Why the name leads to no device this server can drive, in words.
pub fn resolve_use_on<S: smix_target::Sources>(
    host: &smix_target::Host<S>,
    name: &str,
    port: Option<u16>,
    env_port: Option<u16>,
) -> Result<Target, String> {
    let device = host
        .address(name)
        .map_err(|e| match host.registry().unread() {
            // a registry that was not read holds nothing, which is not an answer
            Some((book, why))
                if matches!(
                    e,
                    TargetError::Unknown { .. } | TargetError::NotAddressable(_)
                ) =>
            {
                smix_sdk::consent::unread_registry(book, name, why)
            }
            _ => unaddressed(e),
        })?;
    drives(device.kind, name)?;
    let (port, _) = host
        .port(&smix_target::Ask {
            device: Some(&device.id),
            port,
            env_port,
            platform: Some(smix_target::Platform::of(device.kind)),
        })
        .map_err(|e| e.to_string())?;
    Ok(Target {
        id: device.id,
        kind: device.kind,
        port,
    })
}

/// Whether this server drives a device of `kind`, which the caller named
/// `name`.
///
/// # Errors
///
/// What the device is, and the command line that drives it.
pub fn drives(kind: DeviceKind, name: &str) -> Result<(), String> {
    match kind {
        DeviceKind::Simulator | DeviceKind::Emulator | DeviceKind::PhysicalAndroid => Ok(()),
        DeviceKind::PhysicalIos => Err(format!(
            "{name} is a physical iPhone or iPad. Its runner has to be signed, and this server \
             does not sign one: bring it up with \
             `smix runner up --device {name} --app <bundle-id>`, then drive it with the smix CLI"
        )),
    }
}

/// Why a name reached no device, for a caller of `smix_use`.
fn unaddressed(e: TargetError) -> String {
    match e {
        TargetError::Emulator { alias, address, .. } => emulator_away(&alias, &address),
        // the text ends in the command that registers a phone, and its reader
        // can run commands
        TargetError::Unknown { ref device, .. }
        | TargetError::NotAddressable(NotAddressable { ref device }) => {
            let owner = smix_target::registration::owner_decides(device);
            format!("{owner}\n{e}")
        }
        TargetError::MissingPort { .. }
        | TargetError::PortOwner { .. }
        | TargetError::PortUnreadable { .. }
        | TargetError::NoPlatform(_)
        | TargetError::BadEnvPort(_)
        | TargetError::Registry(_)
        | TargetError::SimctlUnanswered { .. }
        | TargetError::AdbUnanswered { .. } => e.to_string(),
    }
}

/// Why the emulator `alias` names cannot be bound, and what to run first.
pub(crate) fn emulator_away(alias: &str, address: &EmulatorAddress) -> String {
    match address {
        EmulatorAddress::NoIdentityRecorded { serial } => format!(
            "{alias} records the port {serial} and not which emulator it is, and any emulator \
             can take that port. Register it once while yours is running: \
             `smix sim register {alias} --device {serial} --kind emulator`"
        ),
        EmulatorAddress::NotRunning { .. }
        | EmulatorAddress::NotAnswering { .. }
        | EmulatorAddress::At { .. }
        | EmulatorAddress::MovedTo { .. } => format!(
            "{alias} names an Android emulator that is not running, or is not answering adb. \
             Boot it first: `smix sim boot --device {alias}`, then call smix_use again"
        ),
    }
}

/// The `App` for `target`: every one this server drives is built here, so
/// its control knows whether the device is somebody's phone.
#[must_use]
pub fn app_for(target: &Target) -> App {
    App::lazy_for(target.kind, &target.id, target.port)
}

#[cfg(test)]
mod tests {
    use super::{NotAddressable, Target, TargetError, drives, resolve_use_on, unaddressed};
    use smix_simctl::registry::{DeviceKind, MergedRegistry, RegisteredSim, SimRegistry};
    use smix_simctl::{DeviceControlError, SimctlDevice};

    const SIM: &str = "0A000000-0000-4000-8000-0000000005B1";

    struct Nothing;
    impl smix_target::Sources for Nothing {
        fn simulators(&self) -> Result<Vec<SimctlDevice>, DeviceControlError> {
            Ok(Vec::new())
        }
        fn adb_serials(&self) -> Result<Vec<String>, smix_target::AdbError> {
            Ok(Vec::new())
        }
        fn live_emulators(&self) -> Result<Vec<(String, String)>, smix_target::AdbError> {
            Ok(Vec::new())
        }
        fn listed_emulators(
            &self,
        ) -> Result<Vec<smix_target::ListedDevice>, smix_target::AdbError> {
            Ok(Vec::new())
        }
        fn emulator_processes(&self) -> Vec<smix_target::EmulatorProcess> {
            Vec::new()
        }
    }

    fn host() -> smix_target::Host<Nothing> {
        let mut reg = SimRegistry::default();
        let row = |v: serde_json::Value| -> RegisteredSim { serde_json::from_value(v).unwrap() };
        reg.insert(
            "iphone",
            row(
                serde_json::json!({"deviceName": "iPhone Test", "kind": "simulator",
                "udid": SIM, "runtime": "", "deviceType": "", "runnerPort": 22310}),
            ),
        );
        reg.insert(
            "pixel",
            row(
                serde_json::json!({"deviceName": "Pixel", "kind": "emulator",
                "udid": "emulator-6554", "runtime": "", "deviceType": "", "avdName": "p"}),
            ),
        );
        for (alias, kind, udid) in [
            ("handset", "physicalAndroid", "R5CT0000REAL"),
            ("my-iphone", "physicalIos", "00000000-0000000000005B2A"),
        ] {
            reg.insert(
                alias,
                row(
                    serde_json::json!({"deviceName": alias, "kind": kind, "udid": udid,
                    "runtime": "", "deviceType": ""}),
                ),
            );
        }
        reg.insert(
            "portonly",
            row(
                serde_json::json!({"deviceName": "Port only", "kind": "emulator",
                "udid": "emulator-6556", "runtime": "", "deviceType": ""}),
            ),
        );
        let mut view = MergedRegistry::default();
        view.registry = reg;
        smix_target::Host::with(view, None, Nothing)
    }

    #[test]
    fn an_alias_reaches_the_simulator_and_its_registered_port() {
        let h = host();
        for name in ["iphone", "iPhone Test", SIM] {
            assert_eq!(
                resolve_use_on(&h, name, None, None).unwrap(),
                Target {
                    id: SIM.to_string(),
                    kind: DeviceKind::Simulator,
                    port: 22310
                },
                "{name}"
            );
        }
        assert_eq!(
            resolve_use_on(&h, "iphone", Some(1), Some(2)).unwrap().port,
            1
        );
        assert_eq!(resolve_use_on(&h, "iphone", None, Some(2)).unwrap().port, 2);
    }

    #[test]
    fn an_android_device_is_driven_on_its_platform_s_port_and_the_rest_say_what_to_run() {
        let h = host();
        assert_eq!(
            resolve_use_on(&h, "emulator-6600", None, None).unwrap(),
            Target {
                id: "emulator-6600".to_string(),
                kind: DeviceKind::Emulator,
                port: smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT,
            }
        );
        assert_eq!(
            resolve_use_on(&h, "handset", None, None).unwrap(),
            Target {
                id: "R5CT0000REAL".to_string(),
                kind: DeviceKind::PhysicalAndroid,
                port: smix_runner_wire::DEFAULT_ANDROID_RUNNER_PORT,
            }
        );
        let mut refused = 0;
        for (name, says) in [
            (
                "my-iphone",
                "`smix runner up --device my-iphone --app <bundle-id>`",
            ),
            ("R5CT0000FAKE", "sim register <name> --device R5CT0000FAKE"),
            ("pixel", "`smix sim boot --device pixel`"),
            (
                "portonly",
                "`smix sim register portonly --device emulator-6556 --kind emulator`",
            ),
        ] {
            let why = resolve_use_on(&h, name, None, None).expect_err(name);
            assert!(why.contains(says), "{name}: {why}");
            let owner = why.find("is for the phone's owner to decide: ask them first");
            assert_eq!(owner.is_some(), name == "R5CT0000FAKE", "{name}: {why}");
            assert!(owner < why.find(says), "{name}: {why}");
            assert!(!why.contains('{'), "{name}: {why}");
            refused += 1;
        }
        assert_eq!(refused, 4);
    }

    #[test]
    fn an_id_no_platform_claims_is_its_owner_s_to_register() {
        let device = "00008150-000000000000C1C1".to_string();
        let why = unaddressed(TargetError::NotAddressable(NotAddressable { device }));
        let owner = why.find("is for the phone's owner to decide: ask them first");
        assert!(owner.is_some(), "{why}");
        assert!(owner < why.find("sim register"), "{why}");
    }

    #[test]
    fn every_kind_is_driven_but_an_iphone() {
        let driven: Vec<&str> = DeviceKind::ALL
            .into_iter()
            .filter(|kind| drives(*kind, "it").is_ok())
            .map(DeviceKind::word)
            .collect();
        assert_eq!(driven, ["simulator", "emulator", "physical-android"]);
    }
}
