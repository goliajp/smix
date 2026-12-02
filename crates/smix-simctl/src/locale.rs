//! A simulator's language: `AppleLanguages` and `AppleLocale` in its global
//! preferences, written through its cfprefsd while it runs and into the
//! file while it is shut down.

use std::path::PathBuf;

use crate::{DeviceControlError, SimctlClient, defaults_key_is_absent};

/// Where a locale change landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocaleWritten {
    /// Through the running simulator's cfprefsd; apps already running keep
    /// the old one until they start again.
    Running,
    /// Into the preferences file of a simulator that is shut down; it is
    /// what the simulator starts with.
    OnDisk,
}

impl SimctlClient {
    /// The first of `AppleLanguages` (`en-US`), `None` when it is unset.
    pub async fn current_locale(&self, udid: &str) -> Result<Option<String>, DeviceControlError> {
        if self.is_shut_down(udid).await? {
            return read_on_disk(udid).await;
        }
        let out = match self
            .spawn_defaults(udid, &["read", "-g", "AppleLanguages"])
            .await
        {
            Ok(s) => s,
            Err(DeviceControlError::NonZeroExit { ref stderr, .. })
                if defaults_key_is_absent(stderr) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        // `(\n    "en-US"\n)`: the first quoted token
        Ok(out
            .split('"')
            .nth(1)
            .filter(|t| !t.is_empty())
            .map(str::to_owned))
    }

    /// Set `AppleLanguages` to `language`, a BCP-47 tag (`en-US`), and
    /// `AppleLocale`, the region format, to `locale` (`en_US`) when given.
    ///
    /// A simulator that is shut down has no cfprefsd to ask, and `simctl
    /// spawn` refuses it, so its preferences file is written instead; it
    /// starts with the new locale. Nothing caches that file while the
    /// simulator is off.
    pub async fn set_locale(
        &self,
        udid: &str,
        language: &str,
        locale: Option<&str>,
    ) -> Result<LocaleWritten, DeviceControlError> {
        if self.is_shut_down(udid).await? {
            let file = prefs_file(udid)?;
            let langs = format!("[\"{language}\"]");
            plutil(&["-replace", "AppleLanguages", "-json", &langs], &file).await?;
            if let Some(locale) = locale {
                plutil(&["-replace", "AppleLocale", "-string", locale], &file).await?;
            }
            return Ok(LocaleWritten::OnDisk);
        }
        self.spawn_defaults(udid, &["write", "-g", "AppleLanguages", "-array", language])
            .await?;
        if let Some(locale) = locale {
            self.spawn_defaults(udid, &["write", "-g", "AppleLocale", locale])
                .await?;
        }
        Ok(LocaleWritten::Running)
    }

    /// The first of `AppleLanguages` and `AppleLocale` from the preferences
    /// file of a simulator that is shut down, each `None` when unset.
    pub async fn locale_on_disk(
        &self,
        udid: &str,
    ) -> Result<(Option<String>, Option<String>), DeviceControlError> {
        let file = prefs_file(udid)?;
        Ok((
            extract(&file, "AppleLanguages.0").await?,
            extract(&file, "AppleLocale").await?,
        ))
    }

    /// Whether simctl lists `udid` as shut down.
    pub async fn is_shut_down(&self, udid: &str) -> Result<bool, DeviceControlError> {
        let devices = self.list_devices().await?;
        let device = devices
            .iter()
            .find(|d| d.udid.eq_ignore_ascii_case(udid))
            .ok_or_else(|| DeviceControlError::Malformed {
                subcommand: "list devices".into(),
                detail: format!("{udid} is not a simulator simctl lists"),
            })?;
        Ok(device.state == "Shutdown")
    }
}

/// `.GlobalPreferences.plist` of a simulator, which simctl writes when it
/// creates one.
fn prefs_file(udid: &str) -> Result<PathBuf, DeviceControlError> {
    let file = crate::poster_store::data_dir(udid)
        .map(|d| d.join("Library/Preferences/.GlobalPreferences.plist"))
        .ok_or_else(|| DeviceControlError::Malformed {
            subcommand: "locale".into(),
            detail: "HOME is not set, so the simulator's files cannot be found".into(),
        })?;
    if !file.is_file() {
        return Err(DeviceControlError::Malformed {
            subcommand: "locale".into(),
            detail: format!(
                "{} is not there; boot the simulator once and set the locale again",
                file.display()
            ),
        });
    }
    Ok(file)
}

async fn read_on_disk(udid: &str) -> Result<Option<String>, DeviceControlError> {
    extract(&prefs_file(udid)?, "AppleLanguages.0").await
}

async fn extract(file: &std::path::Path, key: &str) -> Result<Option<String>, DeviceControlError> {
    let path = file.to_string_lossy();
    let out = tokio::process::Command::new("plutil")
        .args(["-extract", key, "raw", "-o", "-", &path])
        .output()
        .await?;
    // a key that is not there is "unset", which plutil says by failing
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|t| !t.is_empty()))
}

async fn plutil(args: &[&str], file: &std::path::Path) -> Result<(), DeviceControlError> {
    let path = file.to_string_lossy();
    let out = tokio::process::Command::new("plutil")
        .args(args)
        .arg(&*path)
        .output()
        .await?;
    if out.status.success() {
        return Ok(());
    }
    let mut argv = vec!["plutil".to_owned()];
    argv.extend(args.iter().map(|a| (*a).to_owned()));
    argv.push(path.into_owned());
    Err(DeviceControlError::NonZeroExit {
        subcommand: "plutil".into(),
        argv,
        code: out.status.code().unwrap_or(-1),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        wall_ms: 0,
    })
}
