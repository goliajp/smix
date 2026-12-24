use std::fmt;

use crate::*;

/// Arguments for [`Step::LaunchApp`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LaunchAppArgs {
    /// Bundle id to launch.
    pub app_id: String,
    /// Whether to wipe MMKV / NSUserDefaults before launching.
    #[serde(default)]
    pub clear_state: bool,
    /// Whether to wipe the Keychain before launching.
    #[serde(default)]
    pub clear_keychain: bool,
    /// maestro yaml `permissions: { name: allow|deny|unset }`.
    /// Empty = no permission changes. Applied in mapping iteration order
    /// before launch.
    #[serde(default)]
    pub permissions: Vec<(String, MaestroPermissionAction)>,
    /// maestro yaml `arguments: [...]`: the process's arguments on iOS, on
    /// Android string extras of the intent, a name and then its value.
    #[serde(default)]
    pub arguments: Vec<String>,
    /// maestro yaml `stopApp: bool` (default true).
    #[serde(default = "default_stop_app")]
    pub stop_app: bool,
    /// maestro yaml `waitForInteractiveMs: <ms>`. When set (and
    /// stopApp is true — so we go through the cooperative launch
    /// pathway), threads through to
    /// `SessionAppLifecycleRequest.wait_for_interactive_ms` on the
    /// runner. The runner polls the a11y tree at 500 ms cadence
    /// and re-snapshots each iteration: without the refresh, a
    /// Fabric mount-item drain that lands mid-poll is read off a
    /// stale snapshot and the tree looks empty. `None` = dispatch
    /// and return as soon as the app reaches foreground.
    #[serde(default)]
    pub wait_for_interactive_ms: Option<u64>,
    /// `front: <appId>`: the app expected in front after the launch, when
    /// the launched one hands over to it. `None` expects the launched app.
    #[serde(default)]
    pub front: Option<String>,
}

/// Arguments for [`Step::ClearAppData`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ClearAppDataArgs {
    /// launchArguments forwarded to the cooperative runner-side
    /// launch. Empty vec = no arguments.
    pub launch_args: Vec<String>,
    /// launchEnvironment forwarded to the cooperative runner-side
    /// launch. Empty map = no environment overrides.
    pub launch_env: std::collections::BTreeMap<String, String>,
}

/// A variable's value can be a secret: `launch_env` is said by its names.
impl fmt::Debug for ClearAppDataArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ClearAppDataArgs {
            launch_args,
            launch_env,
        } = self;
        f.debug_struct("ClearAppDataArgs")
            .field("launch_args", launch_args)
            .field("launch_env", &launch_env.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// Arguments for [`Step::ResetAppData`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResetAppDataArgs {
    /// URL scheme string (`simctl openurl <UDID> <url>`).
    pub url: String,
    /// Completion-signal wait strategy. `None` = fire URL and
    /// return immediately (no wait). See [`ResetAppDataWaitFor`]
    /// for supported variants.
    pub wait_for: Option<ResetAppDataWaitFor>,
    /// Timeout in ms for the wait_for path. Ignored when
    /// `wait_for` is None. Default 5000 at the parser layer.
    pub timeout_ms: u64,
}

/// Arguments for [`Step::ClearUserDefaults`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClearUserDefaultsArgs {
    /// NSUserDefaults keys to delete.
    pub keys: Vec<String>,
    /// Target defaults domain. `None` ⇒ flow's resolved app id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_id: Option<String>,
}

/// Arguments for [`Step::KillApp`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KillAppArgs {
    /// Bundle id to terminate; `None` (bare `- killApp`) means the
    /// current app, resolved from the last launched bundle.
    pub app_id: Option<String>,
}

/// Arguments for [`Step::ClearState`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClearStateArgs {
    /// Bundle id to wipe; `None` (bare `- clearState`) means the
    /// current app, resolved from the last launched bundle.
    pub app_id: Option<String>,
}

/// Arguments for [`Step::SetPermissions`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetPermissionsArgs {
    /// Bundle id; `None` ⇒ runtime resolves from `last_bundle`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    /// Permission directives in mapping iteration order.
    pub permissions: Vec<(String, MaestroPermissionAction)>,
}

/// Arguments for [`Step::AddMedia`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AddMediaArgs {
    /// Absolute or relative paths to media files.
    pub paths: Vec<String>,
}

/// Arguments for [`Step::SetEnvironment`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetEnvironmentArgs {
    /// `(setting, value)`, in the order they are applied.
    pub settings: Vec<(String, String)>,
}
