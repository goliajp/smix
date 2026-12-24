//! An app's own preferences in a simulator, asked by the path of the plist
//! in the app's container.
//!
//! By that path and not by the bundle's name: `defaults` in a simulator
//! finds no domain under the name of an app that has a container, whatever
//! the app wrote, and cfprefsd keeps the values. After a clear that asked
//! by name, the app's next start read its old value in 20 of 20 rounds on
//! iOS 27.0 and 5 of 6 on 26.5, and a value written again unchanged never
//! reached the disk. Asked by path, a whole delete before the files went
//! (7 of 7 rounds) and a delete of one key (4 of 4) left no old value, on
//! 26.5, 2026-12-24.
//!
//! A plist that is gone already says nothing of what cfprefsd holds. Asking
//! by its path is what makes cfprefsd let go of that too, so a delete is
//! asked for whether the plist is there or not. A *read* by path has the
//! same effect: it cannot be used to check that a delete worked.

use crate::{DeviceControlError, SimctlClient, bplist::Value, defaults_key_is_absent, simctl_run};
use std::path::Path;

impl SimctlClient {
    /// `defaults <verb>` of the preferences the app keeps in `container`,
    /// or of one `key` of them; `None` when there is nothing of the kind.
    ///
    /// `defaults` finding nothing is believed only when the plist does not
    /// hold it either: taken alone it once meant that the question was put
    /// in a way this runtime does not answer.
    async fn ask_app_prefs(
        &self,
        udid: &str,
        container: &str,
        bundle_id: &str,
        verb: &str,
        key: Option<&str>,
    ) -> Result<Option<String>, DeviceControlError> {
        let domain = prefs_domain(container, bundle_id);
        let args: Vec<&str> = [verb, &domain].into_iter().chain(key).collect();
        let words = match self.spawn_defaults(udid, &args).await {
            Ok(out) => return Ok(Some(out)),
            Err(DeviceControlError::NonZeroExit { stderr, .. })
                if defaults_key_is_absent(&stderr) =>
            {
                stderr
            }
            Err(e) => return Err(e),
        };
        let plist = format!("{domain}.plist");
        let why = match crate::notifications::plist(Path::new(&plist)) {
            Ok(None) => return Ok(None),
            Ok(Some(kept)) if !holds(&kept, key) => return Ok(None),
            Ok(Some(_)) => format!("{plist} holds it"),
            Err(e) => format!("whether the plist holds it was not read: {e}"),
        };
        Err(DeviceControlError::Malformed {
            subcommand: format!("defaults {verb}"),
            detail: format!(
                "it found no {} of {bundle_id}, and {why}. It said: {}",
                key.unwrap_or("preferences"),
                words.trim()
            ),
        })
    }

    /// Delete the preferences the app keeps in `container`, or one `key` of
    /// them. `false` when there was none.
    pub(crate) async fn delete_app_prefs(
        &self,
        udid: &str,
        container: &str,
        bundle_id: &str,
        key: Option<&str>,
    ) -> Result<bool, DeviceControlError> {
        let said = self.ask_app_prefs(udid, container, bundle_id, "delete", key);
        Ok(said.await?.is_some())
    }

    /// Delete the domain under the bundle's name, for a runtime that finds
    /// one there. Finding none says nothing of the app's own preferences.
    pub(crate) async fn delete_named_domain(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        self.delete_named(udid, &[bundle_id]).await.map(drop)
    }

    async fn delete_named(&self, udid: &str, of: &[&str]) -> Result<bool, DeviceControlError> {
        let args: Vec<&str> = ["delete"].into_iter().chain(of.iter().copied()).collect();
        match self.spawn_defaults(udid, &args).await {
            Ok(_) => Ok(true),
            Err(DeviceControlError::NonZeroExit { stderr, .. })
                if defaults_key_is_absent(&stderr) =>
            {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// Whether the app's preferences plist holds anything on disk. Read as a
    /// file, so what cfprefsd holds of the app stays as it is.
    ///
    /// Asked before [`Self::clear_app_sandbox`], `true` is the ground for
    /// saying that the clear took the preferences: `defaults` then had them
    /// to delete, and finding none would have failed the clear. After
    /// `false` nothing shows whether cfprefsd still held any.
    ///
    /// # Errors
    ///
    /// The container was not found, or the plist not read.
    pub async fn app_prefs_on_disk(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<bool, DeviceControlError> {
        let Some(container) = self.data_container(udid, bundle_id).await? else {
            return Ok(false);
        };
        let plist = format!("{}.plist", prefs_domain(&container, bundle_id));
        crate::notifications::plist(Path::new(&plist))
            .map(|kept| kept.is_some_and(|kept| holds(&kept, None)))
            .map_err(|detail| DeviceControlError::Malformed {
                subcommand: "app_prefs_on_disk".into(),
                detail,
            })
    }

    /// The app's Data container on this Mac, `None` when it is not
    /// installed.
    async fn data_container(
        &self,
        udid: &str,
        bundle_id: &str,
    ) -> Result<Option<String>, DeviceControlError> {
        match simctl_run(&["get_app_container", udid, bundle_id, "data"]).await {
            Ok(out) if out.trim().is_empty() => Err(DeviceControlError::Malformed {
                subcommand: "get_app_container".into(),
                detail: format!("empty Data container path for bundle {bundle_id}"),
            }),
            Ok(out) => Ok(Some(out.trim().to_owned())),
            Err(DeviceControlError::NonZeroExit { stderr, .. })
                if stderr.contains("No such file or directory") =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Delete a single key from an app's `NSUserDefaults` with `defaults
    /// delete` run inside the sim, through its cfprefsd (a host-side plist
    /// edit would race that cache). `Ok(false)` when the key was already
    /// absent, or the app is not installed: the contract is "key absent".
    /// (expo-dev-launcher replays its last deep link from such a key.)
    ///
    /// **Terminate the app first** — a running process has its
    /// defaults cached in-memory and may rewrite the key at exit.
    pub async fn user_defaults_delete(
        &self,
        udid: &str,
        bundle_id: &str,
        key: &str,
    ) -> Result<bool, DeviceControlError> {
        let own = match self.data_container(udid, bundle_id).await? {
            Some(container) => {
                self.delete_app_prefs(udid, &container, bundle_id, Some(key))
                    .await?
            }
            None => false,
        };
        let named = self.delete_named(udid, &[bundle_id, key]).await?;
        Ok(own || named)
    }

    /// The languages `bundle` set for itself (its own `AppleLanguages`),
    /// empty when it follows the device or is not installed.
    ///
    /// # Errors
    ///
    /// What stopped `defaults`, other than the app having none.
    pub async fn app_languages(
        &self,
        udid: &str,
        bundle: &str,
    ) -> Result<Vec<String>, DeviceControlError> {
        let Some(container) = self.data_container(udid, bundle).await? else {
            return Ok(Vec::new());
        };
        let said = self
            .ask_app_prefs(udid, &container, bundle, "read", Some("AppleLanguages"))
            .await?;
        Ok(said.map_or_else(Vec::new, |out| crate::settings::listed(&out)))
    }
}

/// The app's preferences as `defaults` takes them by path: the plist without
/// its extension.
fn prefs_domain(container: &str, bundle_id: &str) -> String {
    let base = container.trim_end_matches('/');
    format!("{base}/Library/Preferences/{bundle_id}")
}

/// Whether a preferences plist holds `key`, or anything at all.
fn holds(plist: &Value, key: Option<&str>) -> bool {
    match (plist, key) {
        (Value::Dict(d), None) => !d.is_empty(),
        (Value::Dict(d), Some(key)) => d.contains_key(key),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::{Value, holds};

    #[test]
    fn an_empty_plist_holds_no_preferences_and_another_key_is_not_this_one() {
        let none = Value::Dict([].into());
        let one = Value::Dict([("a".to_owned(), Value::Bool(false))].into());
        assert!(!holds(&none, None) && !holds(&none, Some("a")));
        assert!(holds(&one, None) && holds(&one, Some("a")));
        assert!(!holds(&one, Some("b")));
        // no dictionary is no answer that there is nothing
        assert!(holds(&Value::Null, None));
    }
}
