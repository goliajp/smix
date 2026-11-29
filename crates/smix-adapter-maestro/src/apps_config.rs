//! `smix-apps.yaml` resolver.
//!
//! Maps a yaml `app:` logical key (e.g., `demoApp`) to a platform-
//! specific bundle id / package + activity. Enables cross-platform yaml
//! flows: the same yaml runs on iOS + Android, only the smix-apps.yaml
//! config differs per project.
//!
//! ## Config schema
//!
//! ```yaml
//! apps:
//!   demoApp:
//!     ios:
//!       bundleId: com.example.app
//!     android:
//!       package: com.example.app
//!       activity: .MainActivity
//! ```
//!
//! Either platform stanza is optional — a yaml flow referencing a
//! logical key that has no entry for the current platform surfaces a
//! [`ResolveError::UnsupportedPlatform`] (caller decides how to render).

use serde::{Deserialize, Serialize};
use smix_driver::Platform;
use std::collections::HashMap;
use thiserror::Error;

/// Top-level config shape — `apps:` map of logical-key → platform table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppsConfig {
    /// Logical-key → platform stanzas. Backing store is a [`HashMap`] for
    /// O(1) resolve.
    #[serde(default)]
    pub apps: HashMap<String, AppEntry>,
}

/// Per-app platform stanzas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    /// iOS bundle id (matches `appId:` literal semantics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios: Option<IosApp>,
    /// Android package + activity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<AndroidApp>,
}

/// iOS-specific app coords.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IosApp {
    /// Bundle identifier (e.g. `com.example.app`).
    pub bundle_id: String,
}

/// Android-specific app coords.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AndroidApp {
    /// Package name (e.g. `com.example.app`).
    pub package: String,
    /// Activity name (e.g. `.MainActivity` or fully-qualified
    /// `com.example.app.MainActivity`). Empty when omitted: the launch
    /// then asks the device for the package's launcher.
    #[serde(default)]
    pub activity: String,
}

/// Resolved platform-specific app identifier returned by
/// [`AppsConfig::resolve`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedApp {
    /// iOS bundle id — pass directly to `App::launch(bundle_id)`.
    Ios {
        /// Bundle identifier.
        bundle_id: String,
    },
    /// Android package + activity (empty when the config named none).
    Android {
        /// Package name.
        package: String,
        /// Activity name (relative `.MainActivity` or fully-qualified), or empty.
        activity: String,
    },
}

impl ResolvedApp {
    /// Return the primary identifier (iOS bundle id or Android package).
    /// Suitable for `App::launch(<bundle_id>)`.
    #[must_use]
    pub fn primary_id(&self) -> &str {
        match self {
            Self::Ios { bundle_id } => bundle_id,
            Self::Android { package, .. } => package,
        }
    }
}

/// Resolver errors.
#[derive(Debug, Error)]
pub enum ResolveError {
    /// Logical key not in config.
    #[error("smix-apps.yaml: no entry for app `{0}`")]
    UnknownApp(String),
    /// Config entry exists but lacks a stanza for the current platform.
    #[error("smix-apps.yaml: app `{app}` has no `{platform:?}` stanza")]
    UnsupportedPlatform {
        /// Logical app key that was missing a stanza.
        app: String,
        /// Current platform that has no stanza.
        platform: Platform,
    },
    /// Yaml parse failed.
    #[error("smix-apps.yaml parse: {0}")]
    Parse(#[from] serde_norway::Error),
    /// I/O failure reading the config file.
    #[error("smix-apps.yaml io: {0}")]
    Io(String),
}

impl AppsConfig {
    /// Parse a `smix-apps.yaml` from a yaml string.
    pub fn from_yaml(yaml: &str) -> Result<Self, ResolveError> {
        let cfg: Self = serde_norway::from_str(yaml)?;
        Ok(cfg)
    }

    /// Parse from a file path.
    pub fn from_path(path: impl AsRef<std::path::Path>) -> Result<Self, ResolveError> {
        let yaml = std::fs::read_to_string(path.as_ref())
            .map_err(|e| ResolveError::Io(format!("{}: {}", path.as_ref().display(), e)))?;
        Self::from_yaml(&yaml)
    }

    /// Resolve a logical key → platform-specific [`ResolvedApp`].
    pub fn resolve(&self, logical: &str, platform: Platform) -> Result<ResolvedApp, ResolveError> {
        let entry = self
            .apps
            .get(logical)
            .ok_or_else(|| ResolveError::UnknownApp(logical.to_string()))?;
        match platform {
            Platform::Ios => entry
                .ios
                .as_ref()
                .map(|ios| ResolvedApp::Ios {
                    bundle_id: ios.bundle_id.clone(),
                })
                .ok_or_else(|| ResolveError::UnsupportedPlatform {
                    app: logical.to_string(),
                    platform,
                }),
            Platform::Android => entry
                .android
                .as_ref()
                .map(|a| ResolvedApp::Android {
                    package: a.package.clone(),
                    activity: a.activity.clone(),
                })
                .ok_or_else(|| ResolveError::UnsupportedPlatform {
                    app: logical.to_string(),
                    platform,
                }),
        }
    }
}

/// Resolve `flow.app` (logical key) into `flow.app_id` literal in
/// place. No-op when the flow already has `app_id` set or no `app`
/// logical key. Recursively patches embedded `Step::LaunchApp { app_id }`
/// inheritors that were left blank by the parser.
pub fn resolve_app_into_flow(
    flow: &mut crate::Flow,
    apps: &AppsConfig,
    platform: Platform,
) -> Result<(), ResolveError> {
    if !flow.app_id.is_empty() {
        // Legacy literal `appId:` — nothing to resolve.
        return Ok(());
    }
    let Some(logical) = flow.app.clone() else {
        return Ok(()); // no logical key — caller dispatches as-is
    };
    let resolved = apps.resolve(&logical, platform)?;
    let primary = resolved.primary_id().to_string();
    flow.app_id = primary.clone();
    // only a named activity: a guessed one would skip asking the device
    if let ResolvedApp::Android { activity, .. } = &resolved {
        flow.launch_activity = Some(activity.clone()).filter(|a| !a.is_empty());
    }
    // Patch inherited LaunchApp steps (those with empty app_id) so the
    // runtime dispatch path stays oblivious to the logical resolve.
    fill_bare_launch_apps(&mut flow.steps, &primary);
    Ok(())
}

/// Give every `launchApp` written without an app id the flow's own,
/// at any depth: one inside `runFlow: { commands }`, `repeat`, `retry`
/// or `neverVisible` is the same bare `launchApp` as one at the top.
pub(crate) fn fill_bare_launch_apps(steps: &mut [crate::Step], app_id: &str) {
    for step in steps {
        if let crate::Step::LaunchApp { app_id: sid, .. } = step
            && sid.is_empty()
        {
            *sid = app_id.to_string();
        }
        if let Some(body) = body_mut(step) {
            fill_bare_launch_apps(body, app_id);
        }
    }
}

/// The steps a block runs, for the blocks that hold them in place. A
/// `runFlow` naming a file holds none: the file is read when it runs.
fn body_mut(step: &mut crate::Step) -> Option<&mut Vec<crate::Step>> {
    use crate::Step;
    match step {
        Step::RunFlowInline { steps, .. } => Some(steps),
        Step::Repeat { commands, .. } | Step::Retry { commands, .. } => Some(commands),
        Step::NeverVisible { during, .. }
        | Step::Stays {
            span: crate::Span::During(during),
            ..
        } => Some(during),
        Step::Stays { .. } | Step::ExtendedWaitUntilShown { .. } => None,
        Step::UntilEffect { .. }
        | Step::TapOn { .. }
        | Step::SwipeOver { .. }
        | Step::Pinch { .. }
        | Step::Drag { .. }
        | Step::HoverOn { .. }
        | Step::HoverAway
        | Step::RightClickOn { .. }
        | Step::MouseWheel { .. }
        | Step::MouseDrag { .. }
        | Step::SetWindowSize { .. }
        | Step::RepeatTap { .. }
        | Step::DoubleTapOn { .. }
        | Step::LongPressOn { .. }
        | Step::InputTextInto { .. }
        | Step::SetText { .. }
        | Step::InputSecret { .. }
        | Step::CopyTextFrom { .. }
        | Step::RememberBounds { .. }
        | Step::AssertBoundsUnchanged { .. }
        | Step::AssertVideo { .. }
        | Step::AssertVisible { .. }
        | Step::Optional(_)
        | Step::AssertNotVisible { .. }
        | Step::ExtendedWaitUntil { .. }
        | Step::ScrollUntilVisible { .. }
        | Step::RunFlowConditional { .. }
        | Step::TakeScreenshot { .. }
        | Step::TapAtPoint { .. }
        | Step::WebViewEval { .. }
        | Step::WaitForAnimationToEnd { .. }
        | Step::InputText { .. }
        | Step::PressKey { .. }
        | Step::PressKeyCombo(_)
        | Step::Back(_)
        | Step::RunFlow { .. }
        | Step::EraseText { .. }
        | Step::Swipe { .. }
        | Step::LaunchApp { .. }
        | Step::ClearAppData { .. }
        | Step::ResetAppData { .. }
        | Step::ClearUserDefaults { .. }
        | Step::OpenLink { .. }
        | Step::SendPush(_)
        | Step::StopApp
        | Step::Scroll
        | Step::HideKeyboard
        | Step::KillApp { .. }
        | Step::ClearState { .. }
        | Step::ClearKeychain
        | Step::SetClipboard { .. }
        | Step::PasteText { .. }
        | Step::AssertTrue { .. }
        | Step::RunScript { .. }
        | Step::EvalScript { .. }
        | Step::SetLocation { .. }
        | Step::ClearLocation
        | Step::Travel { .. }
        | Step::SetPermissions { .. }
        | Step::AddMedia { .. }
        | Step::SetOrientation { .. }
        | Step::SetPosture { .. }
        | Step::SetEnvironment { .. }
        | Step::RotateCrown { .. }
        | Step::StartRecording { .. }
        | Step::StopRecording
        | Step::AssertScreenshot { .. }
        | Step::AssertCondition { .. }
        | Step::ExtractWithAI { .. }
        | Step::ExpectSignal { .. }
        | Step::ExpectSignals { .. }
        | Step::ExpectLogClean
        | Step::Fixture { .. } => None,
    }
}

// ----------------------------- tests -----------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
apps:
  demoApp:
    ios:
      bundleId: com.example.app
    android:
      package: com.example.app
      activity: .DemoActivity
  simpleApp:
    ios:
      bundleId: com.example.simple
    android:
      package: com.example.simple
"#;

    #[test]
    fn parses_sample_config() {
        let cfg = AppsConfig::from_yaml(SAMPLE).expect("parse ok");
        assert!(cfg.apps.contains_key("demoApp"));
        assert!(cfg.apps.contains_key("simpleApp"));
    }

    #[test]
    fn resolve_ios_returns_bundle_id() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let r = cfg.resolve("demoApp", Platform::Ios).unwrap();
        match r {
            ResolvedApp::Ios { bundle_id } => {
                assert_eq!(bundle_id, "com.example.app");
            }
            _ => panic!("expected Ios"),
        }
    }

    #[test]
    fn resolve_android_returns_package_and_activity() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let r = cfg.resolve("demoApp", Platform::Android).unwrap();
        match r {
            ResolvedApp::Android { package, activity } => {
                assert_eq!(package, "com.example.app");
                assert_eq!(activity, ".DemoActivity");
            }
            _ => panic!("expected Android"),
        }
    }

    #[test]
    fn an_omitted_activity_is_left_for_the_device_to_name() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let r = cfg.resolve("simpleApp", Platform::Android).unwrap();
        assert!(
            matches!(&r, ResolvedApp::Android { activity, .. } if activity.is_empty()),
            "{r:?}"
        );
        let flow = |app: &str| {
            let mut flow = crate::Flow {
                app_id: String::new(),
                app: Some(app.to_string()),
                launch_activity: None,
                steps: vec![],
            };
            resolve_app_into_flow(&mut flow, &cfg, Platform::Android).unwrap();
            flow.launch_activity
        };
        assert_eq!(flow("simpleApp"), None);
        assert_eq!(flow("demoApp").as_deref(), Some(".DemoActivity"));
    }

    #[test]
    fn resolve_unknown_app_errors() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let err = cfg.resolve("doesNotExist", Platform::Ios).unwrap_err();
        assert!(matches!(err, ResolveError::UnknownApp(_)));
    }

    #[test]
    fn resolve_unsupported_platform_errors() {
        // App only in ios, lookup as android
        let yaml = r#"
apps:
  iosOnlyApp:
    ios:
      bundleId: com.ios.only
"#;
        let cfg = AppsConfig::from_yaml(yaml).unwrap();
        let err = cfg.resolve("iosOnlyApp", Platform::Android).unwrap_err();
        assert!(matches!(err, ResolveError::UnsupportedPlatform { .. }));
    }

    #[test]
    fn resolve_app_into_flow_patches_logical_yaml() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let mut flow = crate::Flow {
            app_id: String::new(),
            app: Some("demoApp".to_string()),
            launch_activity: None,
            steps: vec![],
        };
        resolve_app_into_flow(&mut flow, &cfg, Platform::Ios).unwrap();
        assert_eq!(flow.app_id, "com.example.app");
    }

    #[test]
    fn resolve_app_into_flow_noop_when_legacy_app_id_set() {
        let cfg = AppsConfig::from_yaml(SAMPLE).unwrap();
        let mut flow = crate::Flow {
            app_id: "explicit.bundle.id".to_string(),
            app: Some("demoApp".to_string()),
            launch_activity: None,
            steps: vec![],
        };
        resolve_app_into_flow(&mut flow, &cfg, Platform::Ios).unwrap();
        // Legacy literal takes priority — flow.app_id unchanged.
        assert_eq!(flow.app_id, "explicit.bundle.id");
    }
}
