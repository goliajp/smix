use clap::Subcommand;
use std::path::PathBuf;

/// CLI spelling of [`smix_simctl::registry::DeviceKind`].
///
/// A separate type because clap's `ValueEnum` derive belongs to the CLI,
/// not to the registry — the registry is read by things that have no
/// command line.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DeviceKindArg {
    Simulator,
    Emulator,
    PhysicalIos,
    PhysicalAndroid,
}

impl DeviceKindArg {
    pub(crate) fn to_registry(self) -> smix_simctl::registry::DeviceKind {
        use smix_simctl::registry::DeviceKind as K;
        match self {
            DeviceKindArg::Simulator => K::Simulator,
            DeviceKindArg::Emulator => K::Emulator,
            DeviceKindArg::PhysicalIos => K::PhysicalIos,
            DeviceKindArg::PhysicalAndroid => K::PhysicalAndroid,
        }
    }
}

#[derive(Subcommand, Debug)]
pub(crate) enum DiagnosticAction {
    /// Print everything smix has persisted, as JSON.
    ///
    /// The state used to be JSON files you could `cat`; it is an
    /// embedded store now, and this is what keeps it as readable as it
    /// was. A value that is not valid JSON is shown as hex rather than
    /// stopping the dump — this is what you run when something is
    /// already wrong.
    Store {
        /// Which store: the workspace's `.smix`, or another path.
        #[arg(long, default_value = ".smix")]
        root: PathBuf,
    },
    /// Pretty-print the runner's runtime observability snapshot:
    /// recent subprocess argvs + exit codes + timings, open sessions,
    /// sim-health state, supervisor pid, uptime. Calls
    /// `POST /diagnostic/dump` on the runner. When the runner is too
    /// old to serve that route, falls back to the client-side ring
    /// buffer only.
    Dump {
        /// JSON output instead of the human table.
        #[arg(long, default_value_t = false)]
        json: bool,
        /// Path to an external metro log file. If set, the dump tails
        /// the last N lines of this file (see `--metro-log-tail-lines`)
        /// into a `metro log tail` section (and into
        /// `runner.metroLogTail` on the JSON payload). Covers the case
        /// where metro was started externally (e.g. redirected to a log
        /// file), which smix's own log-gate would otherwise skip.
        #[arg(long = "metro-log")]
        metro_log: Option<PathBuf>,
        /// Number of trailing lines to read from `--metro-log`.
        /// Ignored when `--metro-log` is unset.
        #[arg(long = "metro-log-tail-lines", default_value_t = 200)]
        metro_log_tail_lines: usize,
        /// The runner to ask, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
    },
}

/// What `smix sim register` takes.
#[derive(clap::Args, Debug)]
pub(crate) struct RegisterArgs {
    /// The short name this device answers to from now on.
    pub(crate) alias: String,
    /// The device's own identifier: a CoreSimulator UDID, an
    /// `emulator-<port>` serial, or a phone's UDID.
    #[arg(long)]
    pub(crate) device: String,
    /// BCP 47 locale to enforce at boot (e.g. `ja-JP`). Optional.
    #[arg(long)]
    pub(crate) locale: Option<String>,
    /// Dedicated runner port for this sim. Optional.
    #[arg(long = "runner-port", value_parser = crate::args::parse_runner_port)]
    pub(crate) runner_port: Option<u16>,
    /// What the iOS runner's bundle ids start with on this physical iPhone:
    /// `com.example.team` signs it as `com.example.team.SmixRunner` and
    /// `com.example.team.SmixRunnerUITests`, under the caller's own team.
    /// `smix runner up` uses it unless its own `--runner-bundle-prefix` is
    /// given. Refused for any other kind of device.
    #[arg(long = "runner-bundle-prefix", value_parser = smix_simctl::registry::runner_bundle_prefix)]
    pub(crate) runner_bundle_prefix: Option<String>,
    /// What kind of device this is.
    ///
    /// Defaults to a simulator, which is the case that must keep
    /// working without anyone learning a new flag. A physical value
    /// changes two things: the identifier is taken as given rather
    /// than looked up in simctl (which lists no phones), and
    /// destructive actions are refused on it until
    /// `smix sim allow-destructive` is run once.
    #[arg(long, value_enum, default_value_t = DeviceKindArg::Simulator)]
    pub(crate) kind: DeviceKindArg,
    /// Human-readable name for a physical device. Ignored for
    /// simulators, whose name comes from simctl.
    #[arg(long)]
    pub(crate) name: Option<String>,
    /// An emulator's AVD, by name: registers it while it is off, and
    /// `smix sim boot` starts that AVD on the serial's port.
    #[arg(long)]
    pub(crate) avd: Option<String>,
}
