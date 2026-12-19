//! The commands that put text in a field or take it out.

use crate::args::Unsaid;
use crate::platform::RunPlatform;

#[derive(clap::Args, Debug)]
pub(crate) struct FillArgs {
    /// Which field to type into. Use `<kind>:<value>` or `focused`.
    pub(crate) selector: String,
    /// The text to type.
    #[arg(long, conflicts_with = "text_env")]
    pub(crate) text: Option<Unsaid>,
    /// The environment variable holding the text to type, so it is
    /// not on the command line.
    #[arg(long = "text-env")]
    pub(crate) text_env: Option<String>,
    /// The text the field should read after typing, when it rewrites the input.
    #[arg(long, value_name = "TEXT", conflicts_with = "reads_env")]
    pub(crate) reads: Option<Unsaid>,
    /// The environment variable holding the expected reading. The result shows lengths only.
    #[arg(long, value_name = "NAME")]
    pub(crate) reads_env: Option<String>,
    /// Put the text in the field without the keyboard (Android:
    /// `ACTION_SET_TEXT`), so an input method that composes typed
    /// keys into Chinese, Japanese or Korean cannot change it. iOS
    /// refuses it. A flow spells it `method: setText`.
    #[arg(long = "set-text", default_value_t = false)]
    pub(crate) set_text: bool,
    /// Type even where the keyboard focus is not seen in the field: on
    /// iOS the keys are then never held back for the focus, they can go
    /// to another field, and old text may remain. On Android it changes
    /// how the characters are sent and not whether the focus is checked.
    #[arg(long = "force-key-events", default_value_t = false)]
    pub(crate) force_key_events: bool,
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
pub(crate) struct ClearArgs {
    /// Which field to empty. Use `<kind>:<value>` or `focused`.
    pub(crate) selector: String,
    /// Send the delete keys even where the keyboard focus is not seen in
    /// the field: on iOS they are then never held back for the focus, they
    /// can go to another field, and old text may remain. On Android it
    /// does not change whether the focus is checked.
    #[arg(long = "force-key-events", default_value_t = false)]
    pub(crate) force_key_events: bool,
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
