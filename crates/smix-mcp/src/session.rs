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

use smix_simctl::registry::DeviceKind;

mod target;
pub(crate) use target::emulator_away;
pub use target::{Target, app_for, drives, resolve_use, resolve_use_on};

/// The device a session is currently driving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    /// Its UDID or serial.
    pub udid: String,
    /// What kind of device it is.
    pub kind: DeviceKind,
    /// Port its runner answers on.
    pub port: u16,
}

/// How the runner of a bound device is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The runner on the bound port, on the host.
    Apple,
    /// The one runner an Android device has, on the device.
    Android,
}

/// The way to stop the runner of a device of `kind`.
#[must_use]
pub fn release_route(kind: DeviceKind) -> Route {
    match kind {
        DeviceKind::Simulator | DeviceKind::PhysicalIos => Route::Apple,
        DeviceKind::Emulator | DeviceKind::PhysicalAndroid => Route::Android,
    }
}

/// What stopping the bound device's runner came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Released {
    /// An iOS runner, with what else is recorded on its port.
    Apple(smix_capsule::runner::Stopped),
    /// The Android device's runner.
    Android,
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
    in_nobody_s_scope(udid)
}

/// Whether `udid` is outside every scope somebody else holds
/// (`smix lease acquire`), the refusal naming the holder where it is not.
pub fn in_nobody_s_scope(udid: &str) -> Result<(), String> {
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
    pub fn from_env(target: Option<Target>) -> Self {
        let state = Self::new();
        if let Some(Target { id, kind, port }) = target {
            state.bind(Bound {
                udid: id,
                kind,
                port,
            });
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

/// `why` the runner of `udid` was not stopped, and what that leaves: a session
/// that forgot the device could not be told to let it go again.
#[must_use]
pub fn still_bound(why: &str, udid: &str) -> String {
    format!(
        "{why}\n{udid} is still bound to this session: its runner and this session's hold on \
         the device may still be there. Call smix_release again."
    )
}

/// Why `smix_diagnostic_dump` has no answer on `platform`; `None` where it
/// has one.
#[must_use]
pub fn diagnostic_refused(platform: smix_driver::Platform) -> Option<&'static str> {
    match platform {
        smix_driver::Platform::Ios => None,
        smix_driver::Platform::Android => Some(
            "smix_diagnostic_dump reads the iOS runner's /diagnostic/dump; the Android runner \
             has no such route. smix_session_state says what this session is bound to",
        ),
    }
}

/// Why `smix_clear_app_data` cannot clear `bundle_id` through an iOS session
/// that is open for `session_app`, `None` where it can: the session stops and
/// starts its own app, and another one would lose its data while it runs.
#[must_use]
pub fn needs_the_session_of(bundle_id: &str, session_app: Option<&str>) -> Option<String> {
    let now = match session_app {
        Some(app) if app == bundle_id => return None,
        Some(app) => format!("which is open for {app}"),
        None => "and none is open".to_string(),
    };
    Some(format!(
        "smix_clear_app_data needs the app's session, {now}: call smix_launch_app \
         {{ \"bundleId\": \"{bundle_id}\" }} first. Nothing was cleared"
    ))
}

/// A read-only JSON report of what this session is bound to, for the
/// `smix_session_state` MCP tool; `smix status --device <device>` is the CLI's. It is
/// the one report answerable with nothing bound — that is the point:
/// "what am I driving?" before any tool that needs a binding.
pub fn session_state_report(bound: Option<&Bound>) -> String {
    let value = match bound {
        None => serde_json::json!({ "bound": false }),
        Some(b) => serde_json::json!({
            "bound": true,
            "udid": b.udid,
            "kind": b.kind.word(),
            "platform": match smix_target::Platform::of(b.kind) {
                smix_target::Platform::Ios => "ios",
                smix_target::Platform::Android => "android",
            },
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
    fn a_device_s_runner_is_stopped_the_way_of_its_platform() {
        let mut routed = 0;
        for (kind, route) in [
            (DeviceKind::Simulator, Route::Apple),
            (DeviceKind::Emulator, Route::Android),
            (DeviceKind::PhysicalIos, Route::Apple),
            (DeviceKind::PhysicalAndroid, Route::Android),
        ] {
            assert_eq!(release_route(kind), route, "{}", kind.word());
            routed += 1;
        }
        assert_eq!(routed, DeviceKind::ALL.len());
    }

    #[test]
    fn session_state_unbound_reports_bound_false() {
        let json = session_state_report(None);
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(v["bound"], serde_json::json!(false), "got: {json}");
        assert!(v.get("udid").is_none(), "no udid when unbound: {json}");
        assert!(v.get("port").is_none(), "no port when unbound: {json}");
    }

    #[test]
    fn session_state_bound_reports_the_device_its_kind_and_its_port() {
        let json = session_state_report(Some(&Bound {
            udid: "AAAA".into(),
            kind: DeviceKind::Simulator,
            port: 22087,
        }));
        let v: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(v["bound"], serde_json::json!(true), "got: {json}");
        assert_eq!(v["udid"], serde_json::json!("AAAA"), "got: {json}");
        assert_eq!(v["port"], serde_json::json!(22087), "got: {json}");
        assert_eq!(v["kind"], serde_json::json!("simulator"), "got: {json}");
        assert_eq!(v["platform"], serde_json::json!("ios"), "got: {json}");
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
                kind: DeviceKind::Simulator,
                port: 22087
            })
            .is_none()
        );

        let previous = s.bind(Bound {
            udid: "BBBB".into(),
            kind: DeviceKind::Simulator,
            port: 22088,
        });
        assert_eq!(
            previous,
            Some(Bound {
                udid: "AAAA".into(),
                kind: DeviceKind::Simulator,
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
            kind: DeviceKind::Simulator,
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
            kind: DeviceKind::Simulator,
            port: 22087,
        });
        assert_eq!(s.let_go("idle".into()).expect("was bound").udid, "AAAA");
        assert_eq!(s.require().expect_err("let go"), "idle");
        s.bind(Bound {
            udid: "AAAA".into(),
            kind: DeviceKind::Simulator,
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
        assert!(SessionState::from_env(None).current().is_none());
        let pre = SessionState::from_env(Some(Target {
            id: "AAAA".into(),
            kind: DeviceKind::Simulator,
            port: 22099,
        }));
        assert_eq!(
            pre.current().expect("bound"),
            Bound {
                udid: "AAAA".into(),
                kind: DeviceKind::Simulator,
                port: 22099
            }
        );
    }
}
