/// Atomic op in the [`App::launch_fresh`](crate::App::launch_fresh) orchestration plan. Exposed
/// so the plan is testable as a pure function (no `SimctlClient` stub
/// — and a stub wouldn't help much since `SimctlClient` is a ZST).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LaunchFreshOp {
    /// `simctl terminate` on the target — clean SIGTERM, no crash-report
    /// daemon interpretation.
    Terminate,
    /// `simctl uninstall` on the target. Used only when `SMIX_LAUNCH_FRESH_FORCE_REINSTALL=1` is set;
    /// the default clear-state path uses [`SandboxClearInPlace`](LaunchFreshOp::SandboxClearInPlace) to
    /// avoid the iOS 26.5 XCUITest binding loss and
    /// ReportCrash "`<app>` quit unexpectedly" dialog.
    Uninstall,
    /// `simctl install <path>` — reinstalls the .app bundle. Same
    /// note as [`Uninstall`](LaunchFreshOp::Uninstall): only used on the force-reinstall path.
    Install(String),
    /// `simctl privacy reset all` — wipes granted permissions
    /// without touching the app's data. Companion to
    /// [`SandboxClearInPlace`](LaunchFreshOp::SandboxClearInPlace); both make up the default in-place
    /// clear-state path.
    ///
    /// Since smix 1.0.4.
    PrivacyResetAll,
    /// Wipe the app's sandbox
    /// (`Documents/`, `Library/`, `tmp/`) via NSFileManager
    /// on the running sim, without `simctl uninstall`. Preserves
    /// the XCUITest binding and does not trip
    /// ReportCrash. Argument is the target bundle-id.
    SandboxClearInPlace(String),
    KeychainReset,
    Launch,
}

impl LaunchFreshOp {
    /// The device action this op is, when a physical device's opt-in is
    /// asked for before it.
    #[must_use]
    pub fn asks_for(&self) -> Option<&'static str> {
        match self {
            LaunchFreshOp::Uninstall => Some("uninstall"),
            LaunchFreshOp::PrivacyResetAll => Some("privacy_reset_all"),
            LaunchFreshOp::SandboxClearInPlace(_) => Some("clear_app_sandbox"),
            LaunchFreshOp::KeychainReset => Some("keychain_reset"),
            LaunchFreshOp::Terminate | LaunchFreshOp::Install(_) | LaunchFreshOp::Launch => None,
        }
    }
}

/// Pure planner for [`App::launch_fresh`](crate::App::launch_fresh) — computes the simctl op
/// sequence + warnings from `(clear_state, clear_keychain, app_path)`.
///
/// Maestro `launchApp.clearState` semantic is "wipe app data without
/// removing other apps", and iOS exposes no native per-app data wipe
/// API. The closest aligned host-side path is `simctl uninstall`
/// followed by `simctl install <app_path>`. So `clear_state=true`
/// only triggers a real wipe when `app_path` is supplied (typically
/// by the adapter reading `SMIX_APP_PATH_<BUNDLE_NORMALIZED>`);
/// otherwise it gracefully falls back to the non-clear path
/// (`terminate + launch`) with a warning.
#[must_use]
pub fn plan_launch_fresh_calls(
    clear_state: bool,
    clear_keychain: bool,
    app_path: Option<&str>,
) -> (Vec<LaunchFreshOp>, Vec<String>) {
    plan_launch_fresh_calls_v2(clear_state, clear_keychain, app_path, false)
}

/// Extended planner with an explicit `force_reinstall`. `false` (the
/// default) clears the sandbox and privacy in place instead of
/// uninstall + install, which loses the XCUITest binding and raises a
/// "quit unexpectedly" dialog; `true` (`SMIX_LAUNCH_FRESH_FORCE_REINSTALL=1`)
/// reinstalls bit for bit.
///
/// Since smix 1.0.4.
#[must_use]
pub fn plan_launch_fresh_calls_v2(
    clear_state: bool,
    clear_keychain: bool,
    app_path: Option<&str>,
    force_reinstall: bool,
) -> (Vec<LaunchFreshOp>, Vec<String>) {
    // Terminate is always first — clean SIGTERM before any wipe.
    let mut ops = vec![LaunchFreshOp::Terminate];
    let mut warnings = Vec::new();
    if clear_state {
        if force_reinstall {
            match app_path {
                Some(path) => {
                    ops.push(LaunchFreshOp::Uninstall);
                    ops.push(LaunchFreshOp::Install(path.to_string()));
                }
                None => {
                    warnings.push(
                        "launch_fresh: force_reinstall=1 but app_path missing — cannot \
                         reinstall; falling back to in-place clear"
                            .to_string(),
                    );
                    ops.push(LaunchFreshOp::PrivacyResetAll);
                    ops.push(LaunchFreshOp::SandboxClearInPlace(String::new()));
                }
            }
        } else {
            // Default: in-place sandbox clear + privacy reset.
            // No uninstall/install → XCUITest binding preserved
            // + no ReportCrash dialog.
            //
            // The SandboxClearInPlace op receives an empty string
            // here; the executor fills it in from the target bundle-id
            // that App::launch_fresh already knows.
            ops.push(LaunchFreshOp::PrivacyResetAll);
            ops.push(LaunchFreshOp::SandboxClearInPlace(String::new()));
            if app_path.is_some() {
                warnings.push(
                    "launch_fresh: app_path set but in-place clear used (v1.0.4 default); \
                     set SMIX_LAUNCH_FRESH_FORCE_REINSTALL=1 to fall back to \
                     uninstall+install for a bit-for-bit reinstall"
                        .to_string(),
                );
            }
        }
    }
    if clear_keychain {
        ops.push(LaunchFreshOp::KeychainReset);
    }
    ops.push(LaunchFreshOp::Launch);
    (ops, warnings)
}
