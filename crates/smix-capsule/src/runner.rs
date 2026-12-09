//! `smix runner up/down` — XCUITest runner (SmixRunner) lifecycle.
//!
//! The runner is an XCUITest bundle kept alive by `test_runForever`; the
//! host-side `xcodebuild test` process IS the session. A leftover
//! xcodebuild keeps the device's testmanagerd automation slot occupied,
//! blocking every other XCUITest client on that sim — so the process
//! handle is recorded in the device's lease (see [`crate::runner_state`])
//! and teardown is a product responsibility, not a script convention.

use crate::holder_gate::DownError;
use crate::runner_rows::{
    forget_runner_lease, record_forward_lease, record_runner_lease, record_supervisor_lease,
    stop_forwards,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod bring_up;
mod health;
mod ios_down;
mod ios_up;
mod project;
mod screenshot;
mod serving;
mod supervise;
use bring_up::*;
pub use health::*;
pub use ios_down::*;
pub use ios_up::*;
pub use project::*;
pub use screenshot::*;
pub use serving::*;
pub use supervise::*;

/// Persisted handle for the host-side xcodebuild process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerState {
    /// Host-side `xcodebuild` pid. Checked against `ps` before signalling:
    /// a recorded pid that has been recycled belongs to someone else now.
    pub pid: u32,
    /// Simulator the session drives.
    pub udid: String,
    /// Port the runner's HTTP server answers on.
    pub port: u16,
    /// Where `xcodebuild`'s output is being written. `None` for a runner
    /// recorded before the ledger carried it, or whose row an older smix
    /// rewrote without it.
    pub log: Option<PathBuf>,
    /// Target bundle the runner's XCUIApplication is bound to (None =
    /// runner default, com.apple.Preferences).
    #[serde(default)]
    pub bundle: Option<String>,
    /// Pid of the supervisor sidecar spawned when `runner up`
    /// was invoked with `--supervise`. `None` means no sidecar was
    /// started. `runner down` cascades a SIGTERM to this pid before
    /// tearing down xcodebuild.
    #[serde(default)]
    pub supervisor_pid: Option<u32>,
}

/// Env pairs for the xcodebuild process. Xcode forwards `TEST_RUNNER_*`
/// variables into the XCUITest runner process (prefix stripped); a
/// positional `NAME=VALUE` arg would be a build setting and never reach
/// the runner.
///
/// `record_enabled` sets `TEST_RUNNER_SMIX_RECORD_ENABLED=1`, which
/// activates the swift `EventRecorder.installSwizzle` path plus the
/// `/record/*` routes. The capsule bring-up sets this to true; the
/// bare `smix runner up` path leaves it false for backward compat.
///
/// `port` is forwarded via `TEST_RUNNER_SMIX_RUNNER_PORT=<port>` so
/// Xcode surfaces `SMIX_RUNNER_PORT` inside the swift runner process
/// and its `RunnerPortResolver` binds FlyingFox to the requested port.
/// This is what lets multiple concurrent runners share one host
/// without colliding on the default 22087 port.
pub fn runner_env(
    bundle: Option<&str>,
    record_enabled: bool,
    port: u16,
    attach_without_relaunch: bool,
) -> Vec<(String, String)> {
    let mut env = Vec::new();
    // `XCUIApplication.activate()` foregrounds an app that is already
    // running instead of restarting it, and still starts one that is
    // not — which is what "attach" has to mean for a consumer who
    // navigated somewhere before bringing the runner up. The runner has
    // resolved this mode since `LaunchModeResolver` was written; until
    // now nothing set the variable, so `launch` was the only reachable
    // behaviour.
    if attach_without_relaunch {
        env.push((
            "TEST_RUNNER_SMIX_RUNNER_LAUNCH_MODE".to_string(),
            "activate".to_string(),
        ));
    }
    if let Some(b) = bundle {
        env.push((
            "TEST_RUNNER_SMIX_RUNNER_TARGET_BUNDLE".to_string(),
            b.to_string(),
        ));
    }
    if record_enabled {
        env.push((
            "TEST_RUNNER_SMIX_RECORD_ENABLED".to_string(),
            "1".to_string(),
        ));
    }
    env.push(("TEST_RUNNER_SMIX_RUNNER_PORT".to_string(), port.to_string()));
    // Forward the CLI's compile-time version to the runner so
    // `HealthRoute.responseDetail` can echo it back on `GET /health`.
    // Rust `env!("CARGO_PKG_VERSION")` inside the CLI binary matches
    // `smix-runner-sources::SOURCES_VERSION` because the workspace pins
    // them together. The client then compares this echo against its own
    // CARGO_PKG_VERSION and refuses boot on mismatch — without this,
    // CLI-vs-runner drift makes CLI patches silently no-op against
    // stale Swift sources.
    env.push((
        "TEST_RUNNER_SMIX_RUNNER_VERSION".to_string(),
        env!("CARGO_PKG_VERSION").to_string(),
    ));
    // Forward `.smix/config.yaml interactiveProbe:` (JSON-encoded) to
    // the runner so the `launchApp` handler's interactive-fingerprint
    // probe knows the configured minIdentifierCount + ignore-list.
    // Missing config → env unset → Swift falls back to bundled
    // defaults.
    if let Some(json) = load_interactive_probe_env() {
        env.push(("TEST_RUNNER_SMIX_INTERACTIVE_PROBE_JSON".to_string(), json));
    }
    env
}

/// Read `.smix/config.yaml` looking for the `interactiveProbe:` key.
/// Returns a JSON-encoded string when present, `None` when file absent
/// OR key absent OR file unreadable. The runner side falls back to
/// bundled defaults in either case.
///
/// Yaml → JSON conversion goes via `serde_norway` into a
/// `serde_json::Value` — deliberately no explicit schema on this
/// crate's side, so the `interactiveProbe` mapping can grow without
/// smix-cli needing an update.
fn load_interactive_probe_env() -> Option<String> {
    let root = workspace_root(&std::env::current_dir().ok()?)?;
    let root_value = read_config_yaml(&root)?;
    let probe = root_value.get("interactiveProbe")?;
    serde_json::to_string(probe).ok()
}

/// Read `.smix/config.yaml` under `root` as a schemaless
/// `serde_json::Value`. `None` when the file is absent OR unreadable OR
/// not valid yaml. Deliberately no explicit schema so the config can
/// grow keys without smix-cli needing an update — `interactiveProbe`
/// and `switches` both read their slice off the same parsed value.
fn read_config_yaml(root: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(root.join(".smix/config.yaml")).ok()?;
    serde_norway::from_str(&text).ok()
}

/// The four v2 behavior switches as declared under `.smix/config.yaml`'s
/// `switches:` block. Each is `None` when the key is absent (schemaless:
/// a missing block or missing/non-bool key leaves the field `None`).
/// `None` means "config said nothing" — the CLI resolver then falls
/// through to the `SMIX_*` env var, then to the default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SwitchesConfig {
    /// Fall back to OCR when the accessibility tree yields nothing.
    pub auto_ocr_fallback: Option<bool>,
    /// Allow assertions that ask a model to judge the screen.
    pub enable_ai_assertions: Option<bool>,
    /// Refuse to record a screenshot baseline as a side effect of a
    /// comparison that found none.
    pub assert_screenshot_no_autorecord: Option<bool>,
    /// Reinstall the app on `launchFresh` rather than clearing its data.
    pub launch_fresh_force_reinstall: Option<bool>,
}

/// Read `.smix/config.yaml`'s `switches:` block from the workspace root
/// anchored at the current dir. A missing file / missing block yields an
/// all-`None` [`SwitchesConfig`].
pub fn load_switches() -> SwitchesConfig {
    std::env::current_dir()
        .ok()
        .and_then(|cwd| workspace_root(&cwd))
        .and_then(|root| read_config_yaml(&root))
        .map(|v| switches_from_value(&v))
        .unwrap_or_default()
}

/// Pull the `switches:` block off an already-parsed config value.
/// Schemaless: each key is read via `Value::as_bool`, so a non-bool or
/// absent key stays `None`.
fn switches_from_value(root: &serde_json::Value) -> SwitchesConfig {
    let block = root.get("switches");
    let get = |key: &str| {
        block
            .and_then(|b| b.get(key))
            .and_then(serde_json::Value::as_bool)
    };
    SwitchesConfig {
        auto_ocr_fallback: get("autoOcrFallback"),
        enable_ai_assertions: get("enableAiAssertions"),
        assert_screenshot_no_autorecord: get("assertScreenshotNoAutorecord"),
        launch_fresh_force_reinstall: get("launchFreshForceReinstall"),
    }
}

/// Where a resolved switch value came from. Drives the CLI's named
/// deprecation warn: only `Env` warns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchSource {
    /// `.smix/config.yaml switches.*` supplied the value.
    Config,
    /// The legacy `SMIX_*` env var supplied it (deprecated → CLI warns).
    Env,
    /// Neither config nor env set it; fell through to the default.
    Default,
}

/// A resolved switch: the effective `bool` plus where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedSwitch {
    /// The effective value.
    pub value: bool,
    /// Which layer supplied it — config, environment, or the default.
    pub source: SwitchSource,
}

/// Resolve one switch with priority `config > SMIX_* env > default(false)`.
///
/// `config` is the `switches.*` value (from [`load_switches`]); `Some`
/// wins outright. Otherwise the legacy `env_name` is consulted — present
/// (any value) resolves to its truthiness and marks the source `Env` so
/// the CLI can emit a named deprecation warn. Absent env resolves to
/// `false`/`Default`. This resolver is the ONLY place the four `SMIX_*`
/// names are read on the `smix run` / `--check` path; parser and sdk keep
/// their own env reads solely as the non-CLI (`None`-injection) fallback.
pub fn resolve_switch(config: Option<bool>, env_name: &str) -> ResolvedSwitch {
    if let Some(value) = config {
        return ResolvedSwitch {
            value,
            source: SwitchSource::Config,
        };
    }
    match std::env::var(env_name) {
        Ok(raw) => ResolvedSwitch {
            value: matches!(raw.as_str(), "1" | "true" | "TRUE" | "yes"),
            source: SwitchSource::Env,
        },
        Err(_) => ResolvedSwitch {
            value: false,
            source: SwitchSource::Default,
        },
    }
}

/// Walk up from `start` to the directory containing `.smix/` — the smix
/// workspace root (same anchor the sim registry lives under).
pub fn workspace_root(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        if d.join(".smix").is_dir() {
            return Some(d.to_path_buf());
        }
        dir = d.parent();
    }
    None
}

/// What kind of thing the runner is being built for.
///
/// An enum rather than a pair of optional arguments, so the combination
/// that makes no sense — a simulator with a signing team — cannot be
/// written. A simulator build is unsigned; a device build is nothing
/// without a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerTarget<'a> {
    /// A simulator of any platform. Unsigned, named by id alone.
    Simulator,
    /// A physical device: signed by `team`, and `platform=iOS`.
    Physical {
        /// Apple developer team id.
        team: &'a str,
    },
}

/// argv for the runner session (after the `xcodebuild` word itself).
/// The 2.x face: a simulator destination, which is what every caller
/// meant before physical devices existed.
#[must_use]
pub fn xcodebuild_argv(project: &Path, udid: &str) -> Vec<String> {
    xcodebuild_argv_for(project, udid, RunnerTarget::Simulator)
}

/// The xcodebuild invocation for a runner build, with the device world
/// said explicitly — `platform=iOS,id=…` plus the signing team for a
/// phone, the simulator destination otherwise.
#[must_use]
pub fn xcodebuild_argv_for(project: &Path, udid: &str, target: RunnerTarget<'_>) -> Vec<String> {
    // Per-udid `-derivedDataPath`: two xcodebuilds of one project under the
    // shared DerivedData root contend on an operation-queue lock, and the
    // second sim can hang for 5min+ before failing.
    let derived = format!(".smix/runner/derived-data-{udid}");
    let mut argv = vec![
        "test".into(),
        "-project".into(),
        project.display().to_string(),
        "-scheme".into(),
        crate::runner_scheme::for_device(udid).into(),
        "-destination".into(),
        // A simulator is named by id alone, so xcodebuild reads its
        // platform (iOS, visionOS, tvOS) from the device. A phone keeps
        // `platform=iOS`: named as a simulator, xcodebuild looks for one
        // with a phone's udid, finds nothing, and reports a destination
        // error that says nothing about signing or the device being physical.
        match target {
            RunnerTarget::Simulator => format!("id={udid}"),
            RunnerTarget::Physical { .. } => format!("platform=iOS,id={udid}"),
        },
        "-derivedDataPath".into(),
        derived,
        // Stopping a runner is an interrupt, and an interrupted run would
        // otherwise start `simctl diagnose` and wait for it before exiting.
        "-collect-test-diagnostics".into(),
        "never".into(),
    ];
    if let RunnerTarget::Physical { team } = target {
        // The three together are what makes an unconfigured checkout build
        // for a phone: the team says who signs, the flag lets Xcode create
        // or update the profile rather than failing on a device it has not
        // seen, and the style says the targets are signed automatically.
        // The project sets no style, and Xcode 27 then takes the test
        // target as manually signed: it asks for a provisioning profile
        // by name and stops before compiling.
        argv.push(format!("DEVELOPMENT_TEAM={team}"));
        argv.push("CODE_SIGN_STYLE=Automatic".into());
        argv.push("-allowProvisioningUpdates".into());
    }
    argv
}

/// The command line of `pid` — `Ok(None)` if the pid is gone, `Err` when
/// the process table could not say.
pub(crate) fn pid_command(pid: u32) -> Result<Option<String>, String> {
    smix_lease::procinfo::facts(pid)
        .map(|f| f.map(|f| f.cmd))
        .map_err(|e| format!("cannot read pid {pid}: {e}"))
}

/// The simulator UDID a runner-app process belongs to, read off its
/// executable path.
///
/// A runner app lives under
/// `…/CoreSimulator/Devices/<UDID>/data/Containers/Bundle/…`, so the
/// path is what ties a listening socket back to a sim. The process
/// holding the port is the runner app inside the simulator, not the
/// `xcodebuild` that started the session, and the two are not related by
/// parentage — the app is a child of the sim's own launchd. The path is
/// the link between them.
pub(crate) fn udid_from_device_path(cmd: &str) -> Option<String> {
    let rest = cmd.split("/Devices/").nth(1)?;
    let udid = rest.split('/').next()?;
    // A UDID is 8-4-4-4-12 hex. Anything else under Devices/ is not one,
    // and guessing would hand a sweep the wrong sim.
    let shape: Vec<usize> = udid.split('-').map(str::len).collect();
    let hex = udid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if shape == [8, 4, 4, 4, 12] && hex {
        Some(udid.to_string())
    } else {
        None
    }
}

/// Whether a command line is an `xcodebuild` session driving `udid`.
///
/// `runner_up` puts the sim in `-destination platform=iOS Simulator,
/// id=<UDID>`, which is the only place the session names its device —
/// the port arrives as an environment variable, and macOS does not let
/// one process read another's environment.
pub(crate) fn xcodebuild_drives_udid(cmd: &str, udid: &str) -> bool {
    cmd.contains("xcodebuild") && cmd.contains(&format!("id={udid}"))
}

/// `kill <sig> <pid>`, read back: `Err` names the pid when `kill` could
/// not be run or refused (no such process, not permitted).
pub(crate) fn signal(pid: u32, sig: &str) -> Result<(), String> {
    let out = std::process::Command::new("kill")
        .args([sig, &pid.to_string()])
        .output()
        .map_err(|e| format!("could not run `kill {sig} {pid}` for pid {pid}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "`kill {sig} {pid}` for pid {pid} exited {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// What `runner up` should do beyond starting the process.
///
/// These were trailing positional bools; a third one would have made
/// `up(_, _, _, _, false, _, false, true)` the call site.
#[derive(Clone, Copy, Debug, Default)]
pub struct UpOptions {
    /// Let the runner record events (`capsule up` wants this; bare
    /// `runner up` does not).
    pub record_enabled: bool,
    /// Spawn the `runner supervise` sidecar once `/health` answers.
    pub supervise: bool,
    /// When the port answers `/health` but the session behind it is
    /// unusable, cycle it in place instead of refusing.
    ///
    /// Not a way past the ownership judgement: a runner recorded for
    /// somebody else, or recorded nowhere, is refused with this set
    /// exactly as it is without. What it changes is the one case where
    /// refusing helped nobody — our own runner, wedged, with the fix a
    /// command away.
    pub force_recover: bool,
    /// Foreground the target app instead of relaunching it.
    ///
    /// Bringing the runner up restarts the app, which drops whatever
    /// screen had been navigated to — and then reports the next flow's
    /// failure as `ELEMENT_NOT_FOUND` against a splash screen.
    pub attach_without_relaunch: bool,
}

/// How long `runner up` waits on iOS when `SMIX_RUNNER_UP_TIMEOUT_SECS`
/// does not say: a first run includes a full Swift build.
pub const IOS_UP_TIMEOUT_SECS: u64 = 300;

/// How long `runner up` waits on Android when `SMIX_RUNNER_UP_TIMEOUT_SECS`
/// does not say.
pub const ANDROID_UP_TIMEOUT_SECS: u64 = 180;

/// `runner up`'s wait: `SMIX_RUNNER_UP_TIMEOUT_SECS` when it is set,
/// `default` otherwise.
///
/// # Errors
///
/// When the variable is set to something that is not a whole number of
/// seconds. It used to be passed over in silence, and the caller waited
/// the default while believing they had changed it.
pub fn up_timeout_secs(default: u64) -> Result<u64, String> {
    match std::env::var("SMIX_RUNNER_UP_TIMEOUT_SECS") {
        Err(_) => Ok(default),
        Ok(v) => v.trim().parse().map_err(|_| {
            format!("SMIX_RUNNER_UP_TIMEOUT_SECS={v:?} is not a whole number of seconds")
        }),
    }
}

/// This machine's ledger directory, or the reason there is none.
///
/// Resolved at each recording site rather than threaded down from the
/// CLI: a lease is a fact about the machine, and passing it in from
/// above is what let a workspace root stand in for it for as long as it
/// did.
pub fn machine_leases() -> Result<smix_lease::store::LeaseDir, String> {
    smix_lease::store::LeaseDir::machine().ok_or_else(|| {
        "no machine-level place to keep device ledgers — neither HOME nor \
         XDG_DATA_HOME is set, so there is nowhere to record who holds \
         this device"
            .to_string()
    })
}

#[allow(
    unsafe_code,
    reason = "These tests change the process environment to exercise runner discovery"
)] // env mutation: the thing under test
#[cfg(test)]
mod tests;

#[cfg(test)]
mod target_tests;

#[cfg(test)]
mod record_tests;
