//! What one app sees of the settings, and starting it again so it reads
//! them anew.

use std::collections::BTreeMap;

use smix_driver::looked::Unverified;
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use smix_simctl::SimctlClient;

use super::key::{self, Key, Platform, Value};
use super::miss::Miss;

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
    missed: &mut Vec<Miss>,
) -> Result<serde_json::Value, crate::CliError> {
    let own = match platform {
        Platform::Ios => simctl.app_languages(id, app).await?.into_iter().next(),
        Platform::Android => {
            let l = smix_adb::AdbClient::new()
                .app_locales(id, app)
                .await
                .map_err(crate::CliError::adb)?;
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
        missed.push(Miss::of(
            Key::Language,
            want,
            Unverified::differs(
                Cause::Device,
                ReadValue::word(own.clone()),
                format!(
                    "{app} sets its own language ({own}), so it does not see {}",
                    want.words()
                ),
            ),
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
            simctl.terminate(id, app).await?;
        }
        Platform::Android => {
            smix_adb::AdbClient::new()
                .force_stop(id, app)
                .await
                .map_err(crate::CliError::adb)?;
        }
    }
    crate::sim_launch::run(simctl, device, app, &[], &[]).await
}
