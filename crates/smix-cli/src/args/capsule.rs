use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub(crate) enum CapsuleAction {
    /// Bring up sim + start capture + start runner in record mode.
    Up {
        /// Which device to bring the capsule up on, by UDID or registry alias.
        #[arg(long)]
        device: String,
        /// Bundle id the runner binds to. Required — `capsule up` runs
        /// `runner up`, which refuses to start without a target bundle,
        /// so a capsule without this flag could never complete.
        #[arg(long)]
        app: String,
        /// Foreground the app instead of relaunching it.
        ///
        /// Bringing the capsule up restarts the target app, dropping
        /// whatever screen had been navigated to — and the next flow
        /// then fails with `ELEMENT_NOT_FOUND` against a splash
        /// screen. Same meaning as `smix run --no-launch`, which has
        /// had it for longer.
        #[arg(long = "no-launch", default_value_t = false)]
        no_launch: bool,
        /// Fail instead of degrading when a simulator window is on
        /// screen (Simulator.app on Xcode <= 26; Device Hub on Xcode 27
        /// does not react to a boot, so it never trips this).
        ///
        /// For CI, where a window means something is wrong. On a dev
        /// machine `expo run:ios` opens the simulator UI by design, so a
        /// capsule there degrades to soft with a warning rather than
        /// refusing — a condition that is normal for a whole class of
        /// users reads as an error only once before it reads as noise.
        #[arg(long, default_value_t = false)]
        require_hard: bool,
        /// Allow the "soft capsule" fallback when a Simulator.app (Xcode <= 26)
        /// window is open (otherwise the guard rejects the boot to avoid
        /// contention with a user-visible simulator session).
        #[arg(long)]
        soft: bool,
        /// Skip the `/api/capture/start` request that starts the HLS
        /// capture pipeline. Set this when the flow itself invokes
        /// `simctl io recordVideo` so the two do not contend for the
        /// "Host recording is already in progress" mutex.
        #[arg(long)]
        no_capture: bool,
        /// The runner to start, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
    },
    /// Reverse teardown: runner down + capture stop + sim shutdown.
    Down {
        /// Which device to tear the capsule down on, by UDID or registry alias.
        #[arg(long)]
        device: String,
        /// The port the capsule's runner is recorded on. A capsule's
        /// record names its runner, so this only confirms it: another
        /// port typed here is refused.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
        /// Set after parsing: the port is `SMIX_RUNNER_PORT`'s, not one
        /// typed on the command line.
        #[arg(skip)]
        runner_port_from_env: bool,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum RecordAction {
    /// Start recording to a file.
    Start {
        /// Which device to record, by UDID or registry alias.
        #[arg(long)]
        device: String,
        /// Where to write the mp4.
        #[arg(long)]
        output: PathBuf,
    },
    /// Stop the recording, letting it write its trailer.
    Stop {
        /// Which device to stop recording, by UDID or registry alias.
        #[arg(long)]
        device: String,
    },
    /// Whether this device is recording, and where it is writing.
    Status {
        /// Which device to ask about, by UDID or registry alias.
        #[arg(long)]
        device: String,
    },
}
