use crate::act;
use crate::platform::RunPlatform;
use std::path::PathBuf;
/// Which of the two readers `smix tree` should ask.
///
/// smix has one perception primitive and two things that satisfy it. A
/// flow takes whichever is available, best first, and says which
/// answered. A reader comparing the two needs to ask each by name —
/// and to be told "that one cannot answer here" rather than handed the
/// other, because a comparison silently given the same tree twice
/// reports that the two agree perfectly.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TreeReader {
    /// The app's own semantics tree when it carries the probe, the
    /// accessibility projection otherwise. What a flow does.
    Auto,
    /// The app's semantics tree, through the smix probe.
    Probe,
    /// The accessibility projection, which every app has.
    A11y,
}

impl TreeReader {
    pub(crate) fn to_act(self) -> act::TreeReader {
        match self {
            Self::Auto => act::TreeReader::Auto,
            Self::Probe => act::TreeReader::Probe,
            Self::A11y => act::TreeReader::A11y,
        }
    }
}

#[derive(clap::Args, Debug)]
pub(crate) struct TapArgs {
    /// Selector in `<kind>:<value>` shorthand.
    pub(crate) selector: String,
    /// Which language to read an `ocrText:` selector in — `zh-Hans`,
    /// `ja`, `en`. Repeatable, best first. Left out, the recogniser
    /// works out the language itself; naming the wrong one does not
    /// fail, it misreads.
    #[arg(long = "ocr-locale")]
    pub(crate) ocr_locale: Vec<String>,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
    /// Write a frame to this path the moment the tap returns.
    ///
    /// For UI that does not wait, like a control bar that hides after a
    /// few seconds: about 88 ms after the tap, against 325 ms for a
    /// second command.
    ///
    /// A tap that fails writes nothing: a frame taken after a tap
    /// that did not land looks like evidence and is a picture of the
    /// screen nothing happened on.
    #[arg(long = "then-screenshot", value_name = "OUT")]
    pub(crate) then_screenshot: Option<PathBuf>,
    /// How long to look for the element before tapping, in milliseconds;
    /// it taps as soon as the element is there. 0 looks once.
    ///
    /// Left out, an element is looked for for 5 s whatever names it: an id,
    /// text, label, role, or `ocrText:`. A point is touched where it is and
    /// takes no timeout.
    ///
    /// The bound covers finding the element and aiming at it again when it
    /// had moved, left or been covered by the touch; waiting for an element
    /// still moving to stop is not counted in it.
    #[arg(long = "timeout-ms")]
    pub(crate) timeout_ms: Option<u64>,
}

/// How long a command looks for what it acts on before acting.
#[derive(clap::Args, Debug)]
pub(crate) struct TargetWait {
    /// How long to look for what this acts on, in milliseconds, a look
    /// every 100 ms; it acts as soon as it is there. 0 looks once. Left out,
    /// it is looked for for 5 s.
    #[arg(long = "timeout-ms", default_value_t = smix_driver::TargetLook::USUAL_MS)]
    pub(crate) timeout_ms: u64,
}

/// Which popup `smix system-popup-action` presses, and on which button.
#[derive(clap::Args, Debug)]
pub(crate) struct PopupActionArgs {
    /// Which popup, as `smix system-popups` reports it.
    pub(crate) popup_id: String,
    /// Which button on it, as that same listing reports it.
    pub(crate) button_id: String,
    #[command(flatten)]
    pub(crate) wait: TargetWait,
}

#[derive(clap::Args, Debug)]
pub(crate) struct WaitForArgs {
    /// Which element to wait for, in `<kind>:<value>` shorthand.
    pub(crate) selector: String,
    /// How long to wait, in milliseconds.
    #[arg(long = "timeout-ms", default_value_t = smix_driver::TargetLook::USUAL_MS)]
    pub(crate) timeout_ms: u64,
    /// Which language to read an `ocrText:` selector in — `zh-Hans`,
    /// `ja`, `en`. Repeatable, best first. Left out, the recogniser
    /// works out the language itself; naming the wrong one does not
    /// fail, it misreads.
    #[arg(long = "ocr-locale")]
    pub(crate) ocr_locale: Vec<String>,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
    /// Wait until the element is gone, instead of until it appears.
    ///
    /// Mirrors `smix_assert_not_visible`, which the MCP server has
    /// and the CLI did not — so a flow could wait for a spinner to
    /// show and not for it to disappear.
    #[arg(long)]
    pub(crate) absent: bool,
}

#[derive(clap::Args, Debug)]
pub(crate) struct FillArgs {
    /// Which field to type into. Use `<kind>:<value>` or `focused`.
    pub(crate) selector: String,
    /// The text to type.
    #[arg(long, conflicts_with = "text_env")]
    pub(crate) text: Option<String>,
    /// The environment variable holding the text to type, so it is
    /// not on the command line.
    #[arg(long = "text-env")]
    pub(crate) text_env: Option<String>,
    /// The text the field should read after typing, when it rewrites the input.
    #[arg(long, value_name = "TEXT", conflicts_with = "reads_env")]
    pub(crate) reads: Option<String>,
    /// The environment variable holding the expected reading. The result shows lengths only.
    #[arg(long, value_name = "NAME")]
    pub(crate) reads_env: Option<String>,
    /// Put the text in the field without the keyboard (Android:
    /// `ACTION_SET_TEXT`), so an input method that composes typed
    /// keys into Chinese, Japanese or Korean cannot change it. iOS
    /// refuses it. A flow spells it `method: setText`.
    #[arg(long = "set-text", default_value_t = false)]
    pub(crate) set_text: bool,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct FindArgs {
    /// Which element to look for, in `<kind>:<value>` shorthand.
    #[arg(required_unless_present = "timeout_ms")]
    pub(crate) selector: Option<String>,
    /// Refused by name: `find` looks once, and `wait-for` is the command
    /// that waits. Any value, or none, is taken so that every spelling
    /// reaches the refusal rather than a parse error; the selector is
    /// optional beside it because `--timeout-ms id:x` takes the selector
    /// as the flag's value.
    #[arg(long = "timeout-ms", hide = true, num_args = 0..=1, default_missing_value = "")]
    pub(crate) timeout_ms: Option<String>,
    /// Which language to read an `ocrText:` selector in — `zh-Hans`,
    /// `ja`, `en`. Repeatable, best first. Left out, the recogniser
    /// works out the language itself; naming the wrong one does not
    /// fail, it misreads.
    #[arg(long = "ocr-locale")]
    pub(crate) ocr_locale: Vec<String>,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct PressKeyArgs {
    /// The key's name, read as a flow's `pressKey` reads it, or a key with
    /// modifiers held, as `shift+tab` or `cmd+a`. On an iOS simulator tab,
    /// escape, the arrows and every combination are hardware keys: connect
    /// a keyboard first with `smix sim settings --device <udid> hardware-keyboard=on`.
    pub(crate) key: String,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct ScrollArgs {
    /// Which element to bring into view, in `<kind>:<value>` shorthand.
    /// `ocrText:` works too: after each swipe the tree is read first,
    /// then OCR.
    pub(crate) selector: String,
    /// Which way to look for the element — `down` brings what is below
    /// into view, and the finger moves the other way. `swipe` reads the
    /// same words as the finger's own direction.
    /// `up` / `down` / `left` / `right`.
    #[arg(long)]
    pub(crate) direction: String,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
}

#[derive(clap::Args, Debug)]
pub(crate) struct TreeArgs {
    /// Emit machine-readable JSON instead of the human outline.
    #[arg(long)]
    pub(crate) json: bool,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
    pub(crate) port: Option<u16>,
    /// Device UDID, or an alias / deviceName in the workspace's
    /// `.smix` registry. It finds the runner port that device is
    /// registered on, and — where a verb behaves differently by
    /// platform (fill, find, tap and the rest of the act surface) —
    /// reads the driver from the device's registered kind, so an
    /// Android device is driven through its own runner, not simctl.
    #[arg(long)]
    pub(crate) device: Option<String>,
    /// Which platform the device is, for a device this machine has not
    /// registered. A registered device's own kind is read otherwise.
    #[arg(long, value_enum)]
    pub(crate) platform: Option<RunPlatform>,
    /// Print the software keyboard's keys.
    ///
    /// They are collapsed by default: a key per letter plus
    /// `Next keyboard`, `Dictate`, shift and delete is around sixty
    /// nodes that are the same sixty on every screen of every app,
    /// and this output is read by an AI paying for each one. The
    /// keyboard node itself always prints, with the number of keys
    /// it holds — so nothing disappears without saying so.
    #[arg(long)]
    pub(crate) keyboard: bool,
    /// Which reader to ask: `auto` (default), `probe`, or `a11y`.
    ///
    /// `auto` is what a flow does — the app's own semantics tree
    /// when it carries the probe, the accessibility projection
    /// otherwise — and it is what you want unless you are comparing
    /// the two. Naming one asks that one and fails if it cannot
    /// answer, rather than quietly handing back the other: a tool
    /// comparing two readers that is silently given the same tree
    /// twice reports perfect agreement.
    #[arg(long, default_value = "auto")]
    pub(crate) reader: TreeReader,
}
