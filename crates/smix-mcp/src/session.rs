//! Which device this MCP session is driving, and since when.
//!
//! The server used to read `SMIX_UDID` once at startup and bind to it for
//! the life of the process. That put the choice of device in the client's
//! configuration file — decided before the conversation started, by
//! someone editing JSON — and left no way to answer "use the other
//! simulator" without restarting the client. It also meant a machine with
//! no such variable set got a server whose tools all failed on the same
//! missing binding, saying only that they could not connect.
//!
//! So binding is session state, and the environment is a default for it
//! rather than the only source.

use std::sync::Mutex;

/// The device a session is currently driving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    /// Simulator UDID.
    pub udid: String,
    /// Port its runner answers on.
    pub port: u16,
}

/// Session-scoped device binding.
///
/// Interior mutability because rmcp hands each tool `&self`: the binding
/// has to be changeable from inside a tool call, which is the entire
/// point — `smix_use` is a tool.
#[derive(Debug, Default)]
pub struct SessionState {
    bound: Mutex<Option<Bound>>,
    /// Why nothing is bound, when the server let the device go by itself
    /// rather than because a tool asked.
    let_go: Mutex<Option<String>>,
}

/// What to tell a caller that has not chosen a device yet.
///
/// Names the tool that fixes it. The old failure was a connection error
/// from whichever tool happened to be called first, which describes a
/// symptom of the missing binding rather than the binding.
pub const UNBOUND_HINT: &str = "no device is bound to this session — call smix_use first, and \
     check that it succeeded: { \"udid\": …, \"bundleId\": \"<your-app-bundle-id>\" } (smix_devices \
     lists the UDIDs)";

/// What `smix_use` says when it is called without `bundleId`.
///
/// The runner it brings up refuses to start without an app to attach to,
/// and its refusal is written for the CLI (`--app`), a flag an MCP
/// caller cannot pass. Said here first, in this tool's own words.
pub fn use_needs_a_bundle(bundle_id: Option<&str>, udid: &str) -> Result<(), String> {
    match bundle_id {
        Some(b) if !b.trim().is_empty() => Ok(()),
        _ => Err(format!(
            "smix_use needs bundleId: the app the runner attaches to, e.g. \
             {{ \"udid\": \"{udid}\", \"bundleId\": \"<your-app-bundle-id>\" }}. Nothing was \
             started."
        )),
    }
}

/// Whether `smix_use` may start on `udid`: it names an app, and the
/// device is not in a scope somebody else holds (`smix lease acquire`).
/// The holder is the one `SMIX_LEASE_HOLDER` names in this server's
/// environment, the same as for a CLI command.
pub fn use_may_start(bundle_id: Option<&str>, udid: &str) -> Result<(), String> {
    use_needs_a_bundle(bundle_id, udid)?;
    let Some(dir) = smix_lease::scope::ScopeDir::machine() else {
        return Ok(());
    };
    // a directory that cannot be listed is refused by the check below
    if dir.names().is_ok_and(|n| n.is_empty()) {
        return Ok(());
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| ".".into());
    let host = smix_target::Host::open(&cwd);
    let names = host.scope_names([udid]);
    let ids = |name: &str| names.of(name);
    let me = std::env::var(smix_lease::scope::HOLDER_ENV)
        .ok()
        .filter(|s| !s.is_empty());
    let alive = smix_lease::scope::holder_alive;
    match smix_lease::scope::refusal(&dir, &names.targets, &ids, me.as_deref(), &alive) {
        Some(why) => Err(why),
        None => Ok(()),
    }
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
pub fn resolve_use(name: &str, port: Option<u16>) -> Result<(String, u16), String> {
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
) -> Result<(String, u16), String> {
    use smix_simctl::registry::DeviceKind;
    let device = host.address(name).map_err(|e| e.to_string())?;
    let what = match device.kind {
        DeviceKind::Simulator => None,
        DeviceKind::Emulator => Some("an Android emulator"),
        DeviceKind::PhysicalAndroid => Some("an Android phone"),
        DeviceKind::PhysicalIos => Some("a physical iPhone or iPad"),
    };
    if let Some(what) = what {
        return Err(format!(
            "{name} is {what}, and this server drives iOS simulators. Drive it with \
             the smix CLI, whose commands take --device {name}."
        ));
    }
    let (port, _) = host
        .port(&smix_target::Ask {
            device: Some(&device.id),
            port,
            env_port,
            platform: Some(smix_target::Platform::Ios),
        })
        .map_err(|e| e.to_string())?;
    Ok((device.id, port))
}

impl SessionState {
    /// A session with nothing bound.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A session pre-bound from the environment, when it said anything.
    ///
    /// A default, not a requirement: absent variables leave the session
    /// unbound and every tool pointing at `smix_use`, rather than making
    /// half the server unusable.
    #[must_use]
    pub fn from_env(udid: Option<String>, port: u16) -> Self {
        let state = Self::new();
        if let Some(udid) = udid {
            state.bind(Bound { udid, port });
        }
        state
    }

    /// Bind to a device, replacing any previous binding.
    ///
    /// Returns what was bound before, so the caller can decide whether the
    /// old runner needs releasing — this type tracks the choice, it does
    /// not run teardown.
    pub fn bind(&self, next: Bound) -> Option<Bound> {
        *self.let_go.lock().expect("session lock") = None;
        let mut slot = self.bound.lock().expect("session lock");
        slot.replace(next)
    }

    /// The current binding.
    #[must_use]
    pub fn current(&self) -> Option<Bound> {
        self.bound.lock().expect("session lock").clone()
    }

    /// Drop the binding, returning what it was.
    pub fn release(&self) -> Option<Bound> {
        self.bound.lock().expect("session lock").take()
    }

    /// Drop the binding because the server let the device go, keeping
    /// `why` for the next tool that needs one.
    pub fn let_go(&self, why: String) -> Option<Bound> {
        *self.let_go.lock().expect("session lock") = Some(why);
        self.release()
    }

    /// The current binding, or the error a tool should return without one.
    pub fn require(&self) -> Result<Bound, String> {
        self.current().ok_or_else(|| {
            self.let_go
                .lock()
                .expect("session lock")
                .clone()
                .unwrap_or_else(|| UNBOUND_HINT.to_string())
        })
    }
}

/// A read-only JSON report of what this session is bound to, for the
/// `smix_session_state` MCP tool; `smix status --device` is the CLI's. It is
/// the one report answerable with nothing bound — that is the point:
/// "what am I driving?" before any tool that needs a binding.
pub fn session_state_report(bound: Option<&Bound>) -> String {
    let value = match bound {
        None => serde_json::json!({ "bound": false }),
        Some(b) => serde_json::json!({
            "bound": true,
            "udid": b.udid,
            "port": b.port,
        }),
    };
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

#[cfg(test)]
mod tests {

    #[test]
    fn smix_use_without_a_bundle_says_bundle_id_not_the_cli_flag() {
        let why = use_needs_a_bundle(None, "A6E0").unwrap_err();
        assert!(why.contains("bundleId"), "{why}");
        assert!(!why.contains("--app"), "{why}");
        assert!(use_needs_a_bundle(Some(" "), "A6E0").is_err());
        assert!(use_needs_a_bundle(Some("com.example.app"), "A6E0").is_ok());
    }

    #[test]
    fn an_unbound_session_says_to_call_smix_use_not_to_set_an_env_var() {
        let why = SessionState::new().require().unwrap_err();
        assert!(why.contains("smix_use"), "{why}");
        assert!(!why.contains("SMIX_UDID"), "{why}");
    }
    use super::*;

    #[test]
    fn session_state_unbound_reports_bound_false() {
        let json = session_state_report(None);
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(v["bound"], serde_json::json!(false), "got: {json}");
        assert!(v.get("udid").is_none(), "no udid when unbound: {json}");
        assert!(v.get("port").is_none(), "no port when unbound: {json}");
    }

    #[test]
    fn session_state_bound_reports_udid_and_port() {
        let json = session_state_report(Some(&Bound {
            udid: "AAAA".into(),
            port: 22087,
        }));
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(v["bound"], serde_json::json!(true), "got: {json}");
        assert_eq!(v["udid"], serde_json::json!("AAAA"), "got: {json}");
        assert_eq!(v["port"], serde_json::json!(22087), "got: {json}");
    }

    #[test]
    fn an_unbound_session_names_the_tool_that_binds_one() {
        let s = SessionState::new();
        let err = s.require().expect_err("nothing bound yet");
        assert!(err.contains("smix_use"), "got: {err}");
        assert!(err.contains("smix_devices"), "got: {err}");
    }

    #[test]
    fn binding_replaces_and_hands_back_the_previous_device() {
        let s = SessionState::new();
        assert!(
            s.bind(Bound {
                udid: "AAAA".into(),
                port: 22087
            })
            .is_none()
        );

        let previous = s.bind(Bound {
            udid: "BBBB".into(),
            port: 22088,
        });
        assert_eq!(
            previous,
            Some(Bound {
                udid: "AAAA".into(),
                port: 22087
            })
        );
        assert_eq!(s.current().expect("bound").udid, "BBBB");
    }

    #[test]
    fn releasing_returns_to_the_same_error_a_fresh_session_gives() {
        let s = SessionState::new();
        s.bind(Bound {
            udid: "AAAA".into(),
            port: 22087,
        });
        assert_eq!(s.release().expect("was bound").udid, "AAAA");
        assert!(s.current().is_none());
        assert_eq!(s.require().expect_err("unbound again"), UNBOUND_HINT);
    }

    #[test]
    fn a_device_let_go_says_why_until_one_is_bound_again() {
        let s = SessionState::new();
        s.bind(Bound {
            udid: "AAAA".into(),
            port: 22087,
        });
        assert_eq!(s.let_go("idle".into()).expect("was bound").udid, "AAAA");
        assert_eq!(s.require().expect_err("let go"), "idle");
        s.bind(Bound {
            udid: "AAAA".into(),
            port: 22087,
        });
        s.release();
        assert_eq!(s.require().expect_err("released"), UNBOUND_HINT);
    }

    #[test]
    fn the_environment_is_a_default_not_a_requirement() {
        // Absent, the session is simply unbound — the tools work, they
        // just need a device chosen. Present, it starts bound, which is
        // what a client with an existing config keeps getting.
        assert!(SessionState::from_env(None, 22087).current().is_none());
        let pre = SessionState::from_env(Some("AAAA".into()), 22099);
        assert_eq!(
            pre.current().expect("bound"),
            Bound {
                udid: "AAAA".into(),
                port: 22099
            }
        );
    }
}

#[cfg(test)]
mod resolve_tests {
    use super::resolve_use_on;
    use smix_simctl::registry::{MergedRegistry, RegisteredSim, SimRegistry};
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
        let view = MergedRegistry {
            registry: reg,
            ..MergedRegistry::default()
        };
        smix_target::Host::with(view, None, Nothing)
    }

    #[test]
    fn an_alias_reaches_the_simulator_and_its_registered_port() {
        let h = host();
        for name in ["iphone", "iPhone Test", SIM] {
            assert_eq!(
                resolve_use_on(&h, name, None, None).unwrap(),
                (SIM.to_string(), 22310),
                "{name}"
            );
        }
        assert_eq!(resolve_use_on(&h, "iphone", Some(1), Some(2)).unwrap().1, 1);
        assert_eq!(resolve_use_on(&h, "iphone", None, Some(2)).unwrap().1, 2);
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
}
