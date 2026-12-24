//! `setEnvironment`: settings a run changes and puts back when it ends.
//!
//! A device-level setting is read first, written to the device's ledger
//! with that value, then set and read back. The ledger is what a killed run
//! leaves to `smix cleanup`; a run that ends puts the values back itself.
//! On an iOS simulator a language and a time zone are not written to the
//! device: they are handed to the app by the launches after this step.

use std::collections::BTreeMap;

use smix_driver::looked::Unverified;
use smix_lease::environment::{self as ledger_environment, EnvChange};
use smix_runner_wire::ReadOutcome;
use smix_target::environment::{self, commands, tag};

use super::{Adapter, RunError, RunStepReport, refused::refused};
use crate::timing::ReadFailed;
use crate::{AppLike, SettingReadBack};
use smix_sdk::Cause;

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
    /// The ledger the values from before are kept in, when not this
    /// machine's.
    ledger: Option<smix_lease::store::LeaseDir>,
}

impl Default for EnvState {
    fn default() -> Self {
        Self {
            device: None,
            changed: Vec::new(),
            launch: BTreeMap::new(),
            launched: false,
            adb: std::sync::Arc::new(smix_adb::std_command),
            ledger: None,
        }
    }
}

impl EnvState {
    fn ledger(&self) -> Result<smix_lease::store::LeaseDir, String> {
        let dir = match &self.ledger {
            Some(dir) => Some(dir.clone()),
            None => smix_lease::store::LeaseDir::machine(),
        };
        dir.ok_or_else(|| "no machine ledger directory to keep the values from before in".into())
    }
}

/// Why a setting was not set, and whose failure that is.
pub(super) type Refusal = (Cause, String);

/// Run a blocking settings command off the async runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| (Cause::Smix, format!("settings command panicked: {e}")))?
}

/// What `setting` holds now. A setting the device does not keep is the
/// flow's, a command that did not run this machine's, an answer that is
/// no value of the setting the device's.
fn current(
    device: &str,
    setting: &str,
    app: Option<&str>,
    adb: environment::Adb<'_>,
) -> Result<String, Refusal> {
    let answers = commands::read(device, setting, app)
        .map_err(|e| (Cause::Flow, e))?
        .iter()
        .map(|c| environment::run(device, c, adb))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| (Cause::Host, e))?;
    commands::parse(device, setting, &answers).map_err(|e| (Cause::Device, e))
}

/// Why a setting an iOS launch carries has no read-back.
fn launch_argument(setting: &str) -> String {
    let how = match setting {
        "locale" => "-AppleLanguages and -AppleLocale",
        _ => "TZ in its environment",
    };
    format!(
        "a launch argument cannot be read back: {setting} is handed to the app this launch \
         starts ({how}) and written nowhere on the simulator, so there is nothing to read"
    )
}

fn unverified_setting(read: &environment::ReadBack) -> Option<Unverified> {
    let why = read.why()?;
    match (read.read_outcome(), read.whose()) {
        (ReadOutcome::Matched, _) => None,
        (ReadOutcome::Differs, Some(whose)) => Some(match read.read() {
            Some(value) => Unverified::differs(whose, value.clone(), why),
            None => Unverified::unread(why),
        }),
        (ReadOutcome::Unread, _) | (ReadOutcome::Differs, None) => Some(Unverified::unread(why)),
    }
}

/// What the command line offers for a setting an iOS launch carries: the
/// command that sets it for the whole simulator, spelled as that command
/// reads the tag, or that there is none.
fn whole_simulator(device: &str, setting: &str, value: &str) -> String {
    if setting != "locale" {
        return "`smix sim settings` sets no time zone on a simulator either: it keeps the \
                Mac's"
            .into();
    }
    let Some(language) = tag::language(value) else {
        return format!(
            "`smix sim settings` takes no language {value:?}: it expects {}",
            tag::EXPECTS
        );
    };
    let region = tag::region(value)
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

    /// Keep the values from before in `dir` in place of this machine's
    /// ledger.
    #[cfg(test)]
    pub(crate) fn with_settings_ledger(mut self, dir: smix_lease::store::LeaseDir) -> Self {
        self.environment.ledger = Some(dir);
        self
    }

    pub(super) async fn set_environment(
        &mut self,
        settings: &[(String, String)],
    ) -> Result<RunStepReport, RunError> {
        let Some(device) = self.environment.device.clone() else {
            return Err(refused(
                Cause::Flow,
                "setEnvironment: this run was not told which device it drives",
            )
            .into());
        };
        let mut read_back = Vec::with_capacity(settings.len());
        if let Err(e) = self.set_each(&device, settings, &mut read_back).await {
            // the settings set before the refusal stay in the step's records
            self.read_failed = Some(ReadFailed {
                read: None,
                rows: read_back,
            });
            return Err(e);
        }
        let differs = read_back.iter().find_map(|row| {
            let differs = row.not_verified.as_ref()?.as_differs()?;
            Some((row.setting.clone(), differs.clone()))
        });
        if let Some((setting, differs)) = differs {
            let message = format!("setEnvironment: {setting}: {}", differs.words());
            return Err(self.failed_on_read(message, differs, read_back));
        }
        Ok(RunStepReport::Set(read_back))
    }

    /// Set each of `settings` on `device` in turn, adding its row to
    /// `read_back` once it is set and read.
    async fn set_each(
        &mut self,
        device: &str,
        settings: &[(String, String)],
        read_back: &mut Vec<SettingReadBack>,
    ) -> Result<(), RunError> {
        let fail = |(cause, e): Refusal| -> RunError {
            refused(cause, format!("setEnvironment: {e}")).into()
        };
        let flow = |e: String| (Cause::Flow, e);
        let host = |e: String| (Cause::Host, e);
        for (setting, value) in settings {
            let wanted = commands::device_value(device, setting, value).or_else(|e| {
                if commands::is_ios(device) && matches!(setting.as_str(), "locale" | "timeZone") {
                    Ok(value.clone())
                } else {
                    Err(e)
                }
            });
            let wanted = wanted.map_err(flow).map_err(fail)?;
            if commands::is_ios(device) && matches!(setting.as_str(), "locale" | "timeZone") {
                if self.environment.launched {
                    return Err(fail(flow(format!(
                        "on an iOS simulator this step hands {setting} to the app when it \
                         launches, and this run has launched it already — put \
                         setEnvironment before launchApp. {}",
                        whole_simulator(device, setting, &wanted)
                    ))));
                }
                self.environment.launch.insert(setting.clone(), wanted);
                read_back.push(SettingReadBack {
                    setting: setting.clone(),
                    not_verified: Some(Unverified::unread(launch_argument(setting))),
                });
                continue;
            }
            let app = (setting == "locale")
                .then(|| self.last_bundle.clone())
                .flatten();
            let (d, s, a) = (device.to_owned(), setting.clone(), app.clone());
            let adb = self.environment.adb.clone();
            let before = blocking(move || current(&d, &s, a.as_deref(), &*adb))
                .await
                .map_err(fail)?;
            let change = EnvChange {
                setting: setting.clone(),
                before,
                app: app.clone(),
            };
            let dir = self.environment.ledger().map_err(host).map_err(fail)?;
            let (d, leases) = (device.to_owned(), dir.clone());
            let of_one_that_quit =
                blocking(move || environment::name_the_one_there(&d, &leases).map_err(host));
            if let Some(said) = of_one_that_quit.await.map_err(fail)? {
                eprintln!("setEnvironment: {device}: {said}");
            }
            // the value from before an earlier run that did not put it back
            let change = ledger_environment::record(&dir, device, change)
                .map_err(|e| fail(host(e.to_string())))?;
            self.environment.changed =
                ledger_environment::with_change(&self.environment.changed, change);
            let (d, s) = (device.to_owned(), setting.clone());
            let adb = self.environment.adb.clone();
            // the setting and its value were accepted above: what fails here is a command
            let read = blocking(move || {
                environment::set_and_read(&d, &s, &wanted, app.as_deref(), &*adb).map_err(host)
            })
            .await
            .map_err(fail)?;
            if let Some(why) = read.why() {
                eprintln!("setEnvironment: not verified: {why}");
            }
            read_back.push(SettingReadBack {
                setting: setting.clone(),
                not_verified: unverified_setting(&read),
            });
        }
        Ok(())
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

    /// The settings changed and not put back yet, by name.
    pub(crate) fn settings_changed(&self) -> Vec<String> {
        self.environment
            .changed
            .iter()
            .map(|c| c.setting.clone())
            .collect()
    }

    /// Put back what this run changed, newest first, and drop it from the
    /// ledger; one line for each setting that could not be put back. The
    /// commands that put a value back run on this machine, and so does the
    /// ledger: a line of theirs is the host's.
    pub(super) async fn restore_environment(&mut self) -> Vec<Refusal> {
        let (Some(device), false) = (
            self.environment.device.clone(),
            self.environment.changed.is_empty(),
        ) else {
            return Vec::new();
        };
        let own = self.environment.changed.clone();
        let mut failed: Vec<Refusal> = Vec::new();
        // one at a time, and off the list only once it is back: a run that is
        // ended in the middle says which settings are still changed
        for i in (0..self.environment.changed.len()).rev() {
            let one = self.environment.changed[i].clone();
            let (d, adb) = (device.clone(), self.environment.adb.clone());
            let put =
                tokio::task::spawn_blocking(move || environment::restore(&d, &[one], &*adb)).await;
            let said: Vec<Refusal> = match put {
                Ok(lines) => lines
                    .into_iter()
                    .map(|l| (l.cause(), l.to_string()))
                    .collect(),
                Err(e) => vec![(
                    Cause::Smix,
                    format!("putting the settings back panicked: {e}"),
                )],
            };
            if said.is_empty() {
                self.environment.changed.remove(i);
            }
            failed.extend(said);
        }
        if failed.is_empty()
            && let Err(e) = self.environment.ledger().and_then(|l| {
                ledger_environment::forget_those(&l, &device, &own).map_err(|e| e.to_string())
            })
        {
            return vec![(
                Cause::Host,
                format!("settings put back, but the ledger still lists them: {e}"),
            )];
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_read_back_keeps_the_outcome_cause_and_value() {
        for (answer, expected) in [
            ("echo 1.15", ReadOutcome::Matched),
            ("echo 1.0", ReadOutcome::Differs),
            ("exit 1", ReadOutcome::Unread),
        ] {
            let script = format!(
                "case \"$*\" in *'settings put system font_scale'*) true ;; \
                 *'settings get system font_scale'*) {answer} ;; *) exit 64 ;; esac"
            );
            let adb = || {
                let mut command = std::process::Command::new("sh");
                command.args(["-c", &script, "adb"]);
                Ok(command)
            };
            let read = environment::set_and_read("emulator-6554", "textSize", "1.15", None, &adb)
                .expect("the set command succeeded");
            let unverified = unverified_setting(&read);
            assert_eq!(
                unverified
                    .as_ref()
                    .map_or(ReadOutcome::Matched, Unverified::read_outcome),
                expected
            );
            assert_eq!(unverified.as_ref().map(Unverified::why), read.why());
            assert_eq!(
                unverified.as_ref().and_then(Unverified::whose),
                read.whose()
            );
            assert_eq!(unverified.as_ref().and_then(Unverified::read), read.read());
            if expected == ReadOutcome::Differs {
                assert_eq!(read.whose(), Some(Cause::Device));
                assert_eq!(read.read(), Some(&smix_runner_wire::ReadValue::word("1.0")));
            }
        }
    }
}
