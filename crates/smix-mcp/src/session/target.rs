//! The device a name leads to, whether this server drives its kind, and the
//! `App` built for it.

use smix_sdk::App;
use smix_simctl::registry::DeviceKind;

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

/// The simulator `name` is — its UDID, or an alias or device name in this
/// machine's registry — and the port its runner should be on: `port` when
/// given, then `SMIX_RUNNER_PORT`, then the runner smix brought up on it,
/// then its registered `runnerPort`, then 22087. The same rules the CLI's
/// `--device` follows.
///
/// # Errors
///
/// Why the name leads to no simulator this server can drive, in words.
pub fn resolve_use(name: &str, port: Option<u16>) -> Result<Target, String> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let env_port = smix_target::env_port_here().map_err(|e| e.to_string())?;
    resolve_use_on(&smix_target::Host::open(&cwd), name, port, env_port)
}

/// [`resolve_use`] against a given host, with `SMIX_RUNNER_PORT` already read.
///
/// # Errors
///
/// Why the name leads to no simulator this server can drive, in words.
pub fn resolve_use_on<S: smix_target::Sources>(
    host: &smix_target::Host<S>,
    name: &str,
    port: Option<u16>,
    env_port: Option<u16>,
) -> Result<Target, String> {
    let device = host.address(name).map_err(|e| e.to_string())?;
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
    let what = match kind {
        DeviceKind::Simulator => return Ok(()),
        DeviceKind::Emulator => "an Android emulator",
        DeviceKind::PhysicalAndroid => "an Android phone",
        DeviceKind::PhysicalIos => "a physical iPhone or iPad",
    };
    Err(format!(
        "{name} is {what}, and this server drives iOS simulators. Drive it with \
         the smix CLI, whose commands take --device {name}."
    ))
}

/// The `App` for `target`: every one this server drives is built here, so
/// its control knows whether the device is somebody's phone.
#[must_use]
pub fn app_for(target: &Target) -> App {
    App::lazy_for(target.kind, &target.id, target.port)
}

#[cfg(test)]
mod tests {
    use super::{Target, drives, resolve_use_on};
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
    fn a_device_this_server_cannot_drive_is_refused_by_what_it_is() {
        let err = resolve_use_on(&host(), "emulator-6600", None, None).unwrap_err();
        assert!(
            err.contains("Android emulator") && err.contains("--device"),
            "{err}"
        );
        assert!(resolve_use_on(&host(), "no-such-device", None, None).is_err());
    }

    #[test]
    fn only_a_simulator_is_driven_and_the_rest_are_named() {
        let mut refused = 0;
        for kind in DeviceKind::ALL {
            let what = match kind {
                DeviceKind::Simulator => {
                    drives(kind, "it").expect("a simulator is driven");
                    continue;
                }
                DeviceKind::Emulator => "an Android emulator",
                DeviceKind::PhysicalAndroid => "an Android phone",
                DeviceKind::PhysicalIos => "a physical iPhone or iPad",
            };
            let word = kind.word();
            match drives(kind, "it") {
                Ok(()) => panic!("{word}: driven"),
                Err(why) => assert_eq!(
                    why,
                    format!(
                        "it is {what}, and this server drives iOS simulators. Drive it with \
                         the smix CLI, whose commands take --device it."
                    )
                ),
            }
            refused += 1;
        }
        assert_eq!(refused, 3);
    }
}
