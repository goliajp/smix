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
    let (own, read_by) = match platform {
        Platform::Ios => {
            let own = simctl.app_languages(id, app).await?.into_iter().next();
            (own, AppLanguages::Simctl)
        }
        Platform::Android => {
            let l = smix_adb::AdbClient::new()
                .app_locales(id, app)
                .await
                .map_err(crate::CliError::adb)?;
            let first = l.split(',').map(str::trim).find(|s| !s.is_empty());
            (first.map(str::to_owned), AppLanguages::Adb)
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
            kept_otherwise(app, own, want, read_by),
        ));
    }
    Ok(serde_json::json!({
        "id": app,
        "ownLanguage": own,
        "language": sees.map(|v| v.json()),
    }))
}

/// Where the language the system keeps for one app was read.
#[derive(Debug, Clone, Copy)]
enum AppLanguages {
    Simctl,
    Adb,
}

/// The system keeps `own` for the app, whoever set it: that is what was
/// read, and not that the app chose it.
fn kept_otherwise(app: &str, own: &str, want: &Value, read_by: AppLanguages) -> Unverified {
    let (tool, list) = match read_by {
        AppLanguages::Simctl => ("simctl", "its app languages"),
        AppLanguages::Adb => ("adb", "its app locales"),
    };
    Unverified::differs(
        Cause::Device,
        ReadValue::word(own),
        format!(
            "{tool} reads {own} as the language the system keeps for {app} ({list}), so {app} \
             does not see {}",
            want.words()
        ),
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    fn said(read_by: AppLanguages) -> Unverified {
        let want = Value::Text("ja".into());
        kept_otherwise("com.example.app", "fr", &want, read_by)
    }

    fn held(not: &Unverified, tool: &str, other: &str) {
        let why = not.why();
        assert_eq!(not.whose(), Some(Cause::Device));
        assert_eq!(not.read(), Some(&ReadValue::word("fr")));
        assert_eq!(why.matches(" fr ").count(), 1, "{why}");
        assert_eq!(why.matches(tool).count(), 1, "{why}");
        for absent in [other, "sets", "its own"] {
            assert!(!why.contains(absent), "{why}");
        }
    }

    #[test]
    fn a_simulator_app_kept_in_another_language_names_where_it_was_read() {
        held(&said(AppLanguages::Simctl), "simctl", "adb");
    }

    #[test]
    fn an_android_app_kept_in_another_language_names_where_it_was_read() {
        held(&said(AppLanguages::Adb), "adb", "simctl");
    }

    #[test]
    fn an_app_kept_in_another_language_fails_the_setting() {
        let not = kept_otherwise("a.b", "en", &Value::Text("ja".into()), AppLanguages::Simctl);
        let result = crate::outcome::changes::SIM_SETTINGS.done(None, not.into());
        crate::outcome::held::result_fails_on_what_it_read(result, "sim settings");
    }
}
