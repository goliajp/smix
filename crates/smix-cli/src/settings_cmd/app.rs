//! What one app sees of the settings, and starting it again so it reads
//! them anew.

use std::collections::BTreeMap;

use smix_simctl::SimctlClient;

use super::key::{self, Key, Platform, Value};

/// What `app` sees of the language: its own, when it set one, or the
/// device's. An app that overrides the language a test asked for is a
/// mismatch.
pub(super) async fn app_view(
    simctl: &SimctlClient,
    platform: Platform,
    id: &str,
    app: &str,
    read: &BTreeMap<Key, Value>,
    asked: &[(Key, Value)],
    missed: &mut Vec<String>,
) -> Result<serde_json::Value, String> {
    let own = match platform {
        Platform::Ios => simctl
            .app_languages(id, app)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .next(),
        Platform::Android => {
            let l = smix_adb::AdbClient::new()
                .app_locales(id, app)
                .await
                .map_err(|e| e.to_string())?;
            l.split(',')
                .map(str::trim)
                .find(|s| !s.is_empty())
                .map(str::to_owned)
        }
    };
    let device = read.get(&Key::Language).cloned();
    let sees = own.as_deref().and_then(key::language).or(device);
    if let (Some(own), Some((_, want))) = (&own, asked.iter().find(|(k, _)| *k == Key::Language))
        && !sees.as_ref().is_some_and(|s| want.agrees(s))
    {
        missed.push(format!(
            "{app} sets its own language ({own}), so it does not see {}",
            want.words()
        ));
    }
    Ok(serde_json::json!({
        "id": app,
        "ownLanguage": own,
        "language": sees.map(|v| v.json()),
    }))
}

pub(super) async fn relaunch(
    simctl: &SimctlClient,
    platform: Platform,
    device: &str,
    id: &str,
    app: &str,
) -> Result<(), crate::CliError> {
    match platform {
        Platform::Ios => {
            simctl
                .terminate(id, app)
                .await
                .map_err(|e| crate::CliError::Other(e.to_string()))?;
        }
        Platform::Android => {
            smix_adb::AdbClient::new()
                .force_stop(id, app)
                .await
                .map_err(|e| crate::CliError::Other(e.to_string()))?;
        }
    }
    crate::sim_launch::run(simctl, device, app, &[], &[]).await
}
