//! `hardware-keyboard`: whether an iPhone or iPad simulator has a hardware
//! keyboard connected. Set through CoreSimulator on the Mac and written
//! down on this machine, read through a runner on the device: nothing
//! outside the device reports it, and a device can report a keyboard
//! nobody set through smix.

use std::path::{Path, PathBuf};

use smix_runner_client::{
    Focus, HardwareKeyboard, HttpRunnerClient, KeyboardState, RunnerTransportError,
};

use smix_lease::owners::keyboard as record;

use super::key::Key;
use crate::CliError;

mod switch;

/// Why Android has no such setting.
pub(super) const NOT_ON_ANDROID: &str = "this is an iPhone or iPad simulator's hardware keyboard; an emulator takes \
     `smix press-key` keys and combinations without connecting one";

/// Why the setting is not one of this machine's defaults.
pub(super) fn not_a_default(key: Key) -> Option<&'static str> {
    (key == Key::HardwareKeyboard).then_some(
        "a connected keyboard is a device's state, read through a runner, and a boot has no \
         runner up to read it; set it on the device after `smix runner up`",
    )
}

/// Why the simulator whose runtime is `runtime` takes no hardware keyboard
/// from smix: only an iPhone's or iPad's is measured.
pub(super) fn refused_on(udid: &str, runtime: Option<&str>) -> Option<String> {
    let kind = match runtime {
        Some(r) if r.contains("SimRuntime.iOS") => return None,
        Some(r) if r.contains("SimRuntime.watchOS") => "an Apple Watch simulator",
        Some(r) if r.contains("SimRuntime.tvOS") => "an Apple TV simulator",
        Some(r) if r.contains("SimRuntime.xrOS") => "an Apple Vision Pro simulator",
        Some(_) => "not an iPhone or iPad simulator",
        None => "not a simulator simctl lists with a runtime",
    };
    Some(format!(
        "hardware-keyboard: {udid} is {kind}; connecting a hardware keyboard is measured on \
         iPhone and iPad simulators only, and smix sets it nowhere else"
    ))
}

/// Where this machine keeps which simulators had a keyboard set on.
fn machine() -> Result<PathBuf, String> {
    smix_lease::store::machine_root().ok_or_else(|| {
        "hardware-keyboard: this machine has no directory for smix's records (none of \
         SMIX_MACHINE_DIR, XDG_DATA_HOME and HOME is set), and a keyboard set on through smix \
         is written down there"
            .to_string()
    })
}

/// Write down under `machine` that the keyboard of `udid` was set on
/// through smix, or that it no longer is.
fn written_down(machine: &Path, udid: &str, on: bool) -> Result<(), CliError> {
    let (done, word) = if on {
        (record::record_set(machine, udid), "on")
    } else {
        (record::forget_set(machine, udid), "off")
    };
    done.map_err(|e| {
        let said = format!(
            "hardware-keyboard was set to {word} on {udid}, and that could not be written \
             down: {e}"
        );
        CliError::record_said(&e, said)
    })
}

/// Connect or disconnect the keyboard of the booted simulator `udid`, and
/// write down which: a key is a hardware key only on a keyboard set on
/// through smix.
pub(super) fn set(udid: &str, on: bool) -> Result<(), CliError> {
    let runtime = smix_simctl::devices::runtime_for_device(udid)?;
    if let Some(why) = refused_on(udid, runtime.as_deref()) {
        // the caller asked for what this kind of simulator does not take
        return Err(CliError::said(smix_error::Cause::Flow, why));
    }
    let machine = machine().map_err(CliError::host)?;
    switch::switch().set(udid, on).map_err(CliError::keys)?;
    written_down(&machine, udid, on)
}

/// What reading the keyboard says beside its value.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct KeyboardRead {
    /// Why it is not among the settings read: unknown, which is not off.
    pub(crate) unread: Option<String>,
    /// What the device says that the value read does not.
    pub(crate) note: Option<String>,
    /// That the runner recorded for the device did not answer, so what
    /// the device reports was not read, whatever the value says.
    pub(crate) unanswered: Option<String>,
    /// Whether the device reports a keyboard connected; `None` where it
    /// was not read.
    pub(crate) reported: Option<bool>,
}

/// The setting as read: on where it was set on through smix and the device
/// reports a keyboard connected, off where it was not set through smix,
/// and unknown, with the reason, where the two disagree or one could not
/// be read.
pub(super) fn said(
    udid: &str,
    set: Result<bool, String>,
    device: Result<bool, String>,
) -> (Option<bool>, KeyboardRead) {
    let unknown = |unread: String| {
        let unread = Some(unread);
        (
            None,
            KeyboardRead {
                unread,
                ..Default::default()
            },
        )
    };
    let off = |note: Option<String>| {
        (
            Some(false),
            KeyboardRead {
                note,
                ..Default::default()
            },
        )
    };
    let again = format!("`smix sim settings --device {udid} hardware-keyboard=on`");
    match (set, device) {
        (Err(e), _) => unknown(format!(
            "whether hardware-keyboard was set on for {udid} through smix could not be read: {e}"
        )),
        (Ok(true), Ok(true)) => (Some(true), KeyboardRead::default()),
        (Ok(true), Ok(false)) => unknown(format!(
            "hardware-keyboard was set on for {udid} through smix and the device now reports \
             none connected; set it again with {again}"
        )),
        (Ok(true), Err(why)) => unknown(why),
        (Ok(false), Ok(false)) => off(None),
        (Ok(false), Ok(true)) => off(Some(format!(
            "the device reports a connected hardware keyboard that smix did not set; keys are \
             sent as with none connected until {again} sets it"
        ))),
        (Ok(false), Err(why)) => off(Some(format!(
            "it was not set on through smix, and what the device reports was not read: {why}"
        ))),
    }
}

/// What asking the device for its keyboard came to.
pub(super) enum Asked {
    /// No runner is recorded for the device.
    NoRunner,
    /// Whether one is recorded could not be looked up: why.
    Unrecorded(String),
    /// The runner recorded on this port, and its answer.
    Runner(u16, Result<Option<KeyboardState>, RunnerTransportError>),
}

/// The runner's own words for a state it could not read: the `saw` of its
/// `keyboard_state_unreadable` answer.
fn could_not_read(e: &RunnerTransportError) -> Option<String> {
    let RunnerTransportError::NonSuccessStatus { body, .. } = e else {
        return None;
    };
    let said: serde_json::Value = serde_json::from_str(body).ok()?;
    (said["error"] == "keyboard_state_unreadable")
        .then(|| said["saw"].as_str().map(str::to_owned))?
}

/// Whether a keyboard is connected to `udid`, or why that is not known:
/// unknown, which is not off.
pub(super) fn connected(udid: &str, asked: Asked) -> Result<bool, String> {
    match asked {
        Asked::NoRunner => Err(format!(
            "no runner is recorded for {udid}, and a connected keyboard is read through a \
             runner on the device (bring one up with `smix runner up --device {udid} --app \
             <bundle-id>` and read it with `smix sim settings --device {udid}`)"
        )),
        Asked::Unrecorded(why) => Err(format!(
            "whether a runner is recorded for {udid} could not be looked up: {why}"
        )),
        Asked::Runner(_, Ok(Some(state))) => {
            Ok(state.hardware_keyboard == HardwareKeyboard::Connected)
        }
        Asked::Runner(port, Ok(None)) => Err(format!(
            "the runner recorded for {udid} on port {port} has no keyboard state to report: it \
             serves no /keyboard-state route, as an Apple TV's, an Apple Watch's and an Apple \
             Vision Pro's runner do not, nor a runner of another smix version"
        )),
        Asked::Runner(port, Err(e)) => match could_not_read(&e) {
            Some(saw) => Err(format!(
                "the runner on port {port} could not read the keyboard's state on the device: \
                 {saw}"
            )),
            None => Err(
                unanswered_on(port, &e).unwrap_or_else(|| match e.did_not_answer() {
                    Some(within) => format!(
                        "the runner recorded for {udid} on port {port} {within}; {}",
                        smix_runner_client::NO_ANSWER_NEXT
                    ),
                    None => format!(
                        "the runner recorded for {udid} on port {port} answered with an error: {e}"
                    ),
                }),
            ),
        },
    }
}

/// [`said`], from this machine's record and the runner recorded for `udid`.
pub(super) async fn read(udid: &str) -> (Option<bool>, KeyboardRead) {
    let asked = match crate::runner_target::recorded_runner_port(udid) {
        Ok(None) => Asked::NoRunner,
        Err(e) => Asked::Unrecorded(e.to_string()),
        Ok(Some(port)) => Asked::Runner(
            port,
            // whether a keyboard is connected needs no snapshot of the app
            HttpRunnerClient::new(port)
                .keyboard_state(Focus::Skip)
                .await,
        ),
    };
    let unanswered = match &asked {
        Asked::Runner(port, Err(e)) if could_not_read(e).is_none() => unanswered_on(*port, e),
        Asked::Runner(..) | Asked::NoRunner | Asked::Unrecorded(_) => None,
    };
    let set = machine().and_then(|machine| record::set_through_smix(&machine, udid));
    let device = connected(udid, asked);
    let reported = match &device {
        Ok(on) => Some(*on),
        // why it was not read is in what `said` makes of it
        Err(_) => None,
    };
    let (on, keyboard) = said(udid, set, device);
    let keyboard = KeyboardRead {
        unanswered,
        reported,
        ..keyboard
    };
    (on, keyboard)
}

/// The one sentence for a recorded runner nothing answered on; `None` for
/// a runner that answered with an error or took the request and never
/// answered.
fn unanswered_on(port: u16, e: &RunnerTransportError) -> Option<String> {
    smix_driver::no_runner_answered(e).then(|| {
        smix_runner_client::recorded_and_unanswered(
            port,
            "whether a hardware keyboard is connected",
        )
    })
}

#[cfg(test)]
mod tests;
