//! `setEnvironment`: settings a run changes and puts back when it ends.
//!
//! A device-level setting is read first, written to the device's ledger
//! with that value, then set and read back. The ledger is what a killed run
//! leaves to `smix cleanup`; a run that ends puts the values back itself.
//! An iOS simulator keeps no language or time zone of its own: those are
//! the app's, given to it by the launches after this step.

use std::collections::BTreeMap;

use smix_lease::environment::{self as ledger_environment, EnvChange};
use smix_target::environment::{self, commands};

use super::{Adapter, RunError, RunStepReport, refused::refused};
use crate::{AppLike, SettingReadBack};

/// Makes the `adb` command an Android setting is read and set through.
type AdbMaker = std::sync::Arc<dyn Fn() -> Result<std::process::Command, String> + Send + Sync>;

/// What this run changed, and what its iOS launches are to carry.
pub(super) struct EnvState {
    /// The device driven, when the caller said.
    device: Option<String>,
    /// Device settings changed, each with its value before; oldest first.
    changed: Vec<EnvChange>,
    /// `locale` / `timeZone` for iOS launches.
    launch: BTreeMap<String, String>,
    /// Whether this run has launched the app yet.
    launched: bool,
    /// This machine's adb, unless the caller gave another.
    adb: AdbMaker,
}

impl Default for EnvState {
    fn default() -> Self {
        Self {
            device: None,
            changed: Vec::new(),
            launch: BTreeMap::new(),
            launched: false,
            adb: std::sync::Arc::new(smix_adb::std_command),
        }
    }
}

/// Run a blocking settings command off the async runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("settings command panicked: {e}"))?
}

fn ledger() -> Result<smix_lease::store::LeaseDir, String> {
    smix_lease::store::LeaseDir::machine()
        .ok_or_else(|| "no machine ledger directory to keep the values from before in".into())
}

/// Why a setting an iOS launch carries has no read-back.
fn launch_argument(setting: &str) -> String {
    let (how, what) = match setting {
        "locale" => ("-AppleLanguages and -AppleLocale", "language"),
        _ => ("TZ in its environment", "time zone"),
    };
    format!(
        "a launch argument cannot be read back: {setting} is handed to the app when it \
         launches ({how}), and the simulator keeps no {what} of its own"
    )
}

/// What the command line offers for a setting an iOS launch carries: the
/// command that sets it for the whole simulator, or that there is none.
fn whole_simulator(device: &str, setting: &str, value: &str) -> String {
    if setting != "locale" {
        return "`smix sim settings` sets no time zone on a simulator either: it keeps the \
                Mac's"
            .into();
    }
    let parts: Vec<&str> = value.split(['-', '_']).collect();
    let script = parts.get(1).filter(|p| p.len() == 4);
    let language = match script {
        Some(s) => format!("{}-{s}", parts[0]),
        None => parts[0].to_string(),
    };
    let region = parts
        .iter()
        .skip(1)
        .find(|p| p.len() == 2)
        .map(|r| format!(" region={r}"))
        .unwrap_or_default();
    format!(
        "From the command line, `smix sim settings --device {device} language={language}{region}` \
         sets it for the whole simulator"
    )
}

impl<A: AppLike + ?Sized> Adapter<'_, A> {
    /// Name the device this run drives, so `setEnvironment` can change it.
    #[must_use]
    pub fn with_device_id(mut self, device_id: impl Into<String>) -> Self {
        self.environment.device = Some(device_id.into());
        self
    }

    /// Read and set Android settings through the command `adb` makes, in
    /// place of this machine's adb.
    #[must_use]
    pub fn with_settings_adb(
        mut self,
        adb: impl Fn() -> Result<std::process::Command, String> + Send + Sync + 'static,
    ) -> Self {
        self.environment.adb = std::sync::Arc::new(adb);
        self
    }

    pub(super) async fn set_environment(
        &mut self,
        settings: &[(String, String)],
    ) -> Result<RunStepReport, RunError> {
        let Some(device) = self.environment.device.clone() else {
            return Err(
                refused("setEnvironment: this run was not told which device it drives").into(),
            );
        };
        let fail = |e: String| -> RunError { refused(format!("setEnvironment: {e}")).into() };
        let mut read_back = Vec::with_capacity(settings.len());
        for (setting, value) in settings {
            let wanted = commands::device_value(&device, setting, value).or_else(|e| {
                if commands::is_ios(&device) && matches!(setting.as_str(), "locale" | "timeZone") {
                    Ok(value.clone())
                } else {
                    Err(e)
                }
            });
            let wanted = wanted.map_err(fail)?;
            if commands::is_ios(&device) && matches!(setting.as_str(), "locale" | "timeZone") {
                if self.environment.launched {
                    return Err(fail(format!(
                        "an iOS simulator has no {setting} of its own; it is given to the app \
                         when it launches, and this run has launched it already — put \
                         setEnvironment before launchApp. {}",
                        whole_simulator(&device, setting, &wanted)
                    )));
                }
                self.environment.launch.insert(setting.clone(), wanted);
                read_back.push(SettingReadBack {
                    setting: setting.clone(),
                    verified: false,
                    why: Some(launch_argument(setting)),
                });
                continue;
            }
            let app = (setting == "locale")
                .then(|| self.last_bundle.clone())
                .flatten();
            let (d, s, a) = (device.clone(), setting.clone(), app.clone());
            let adb = self.environment.adb.clone();
            let before = blocking(move || environment::current(&d, &s, a.as_deref(), &*adb))
                .await
                .map_err(fail)?;
            let change = EnvChange {
                setting: setting.clone(),
                before,
                app: app.clone(),
            };
            ledger_environment::record(&ledger().map_err(fail)?, &device, change.clone())
                .map_err(|e| fail(e.to_string()))?;
            self.environment.changed =
                ledger_environment::with_change(&self.environment.changed, change);
            let (d, s) = (device.clone(), setting.clone());
            let adb = self.environment.adb.clone();
            let read =
                blocking(move || environment::set_and_read(&d, &s, &wanted, app.as_deref(), &*adb))
                    .await
                    .map_err(fail)?;
            if let Some(why) = &read.why {
                eprintln!("setEnvironment: not verified: {why}");
            }
            read_back.push(SettingReadBack {
                setting: setting.clone(),
                verified: read.verified,
                why: read.why,
            });
        }
        Ok(RunStepReport::Set(read_back))
    }

    /// The variables an iOS launch carries: `TZ` for a time zone.
    pub(super) fn launch_environment(&mut self) -> Vec<(String, String)> {
        self.environment.launched = true;
        self.environment
            .launch
            .get("timeZone")
            .map(|tz| vec![("TZ".to_string(), tz.clone())])
            .unwrap_or_default()
    }

    /// `arguments`, with the language an iOS launch is to carry.
    pub(super) fn launch_arguments(&self, arguments: &[String]) -> Vec<String> {
        let mut out = arguments.to_vec();
        if let Some(tag) = self.environment.launch.get("locale") {
            out.extend([
                "-AppleLanguages".into(),
                format!("({tag})"),
                "-AppleLocale".into(),
                tag.replace('-', "_"),
            ]);
        }
        out
    }

    /// Put back what this run changed, newest first, and drop it from the
    /// ledger; one line for each setting that could not be put back.
    pub(super) async fn restore_environment(&mut self) -> Vec<String> {
        let (Some(device), false) = (
            self.environment.device.clone(),
            self.environment.changed.is_empty(),
        ) else {
            return Vec::new();
        };
        let changes = std::mem::take(&mut self.environment.changed);
        let d = device.clone();
        let adb = self.environment.adb.clone();
        let failed = tokio::task::spawn_blocking(move || environment::restore(&d, &changes, &*adb))
            .await
            .unwrap_or_else(|e| vec![format!("putting the settings back panicked: {e}")]);
        if failed.is_empty()
            && let Err(e) = ledger()
                .and_then(|l| ledger_environment::forget(&l, &device).map_err(|e| e.to_string()))
        {
            return vec![format!(
                "settings put back, but the ledger still lists them: {e}"
            )];
        }
        failed
    }
}
