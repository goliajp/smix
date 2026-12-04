use crate::platform::RunPlatform;
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub(crate) enum RunnerAction {
    /// Start the runner on a device; blocks until /health answers.
    Up {
        /// The device to bring the runner up on.
        ///
        /// `--device` names the same thing and is accepted, because
        /// `runner down` takes it that way. One pair of commands with
        /// two shapes for the same argument is a trip somebody takes
        /// every time — and the guards and guides that suggested the
        /// flag form were, until now, suggesting something this command
        /// answered with "a similar argument exists: '--supervise'".
        #[arg(value_name = "DEVICE", required_unless_present = "device_flag")]
        device: Option<String>,
        /// The device, named rather than positional. See `device`.
        #[arg(long = "device", conflicts_with = "device")]
        device_flag: Option<String>,
        /// Which runner to bring up: `ios` (XCUITest via xcodebuild) or
        /// `android` (the instrumentation APK). A registered device's own
        /// kind decides when this is left out; an unregistered one is iOS.
        #[arg(long, value_enum)]
        platform: Option<RunPlatform>,
        /// The app under test: `runner up` finishes with it in front. On
        /// a fresh bring-up it is relaunched, or only brought forward with
        /// `--no-launch` — the same on both platforms. On Android it is
        /// also brought forward when the runner was already up and the
        /// app was not in front.
        ///
        /// Required on iOS, where the runner binds its XCUIApplication to
        /// it. Optional on Android, whose runner takes its target from the
        /// App-Bundle-Id header per request — without it, `runner up`
        /// leaves whatever is in front where it is, and never brings an
        /// app nobody named forward. With it, an app killed by `adb
        /// install` is brought back rather than leaving the first step of
        /// the next flow to find the launcher.
        #[arg(long)]
        bundle: Option<String>,
        /// Explicit path to `SmixRunner.xcodeproj`. Wins over
        /// `$SMIX_RUNNER_PROJECT` env and the install-shipped default
        /// under `~/.local/share/smix/runner-sources/ios/`. See resolve_runner_project
        /// cascade in runner.rs.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// Bind the runner to an explicit port. Priority (high → low):
        /// this flag → the device's registered `runnerPort`
        /// (`smix sim register --runner-port`) → `SMIX_RUNNER_PORT` env →
        /// 22087 default. Two sims registered with distinct ports can run their own runner
        /// concurrently without collision.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT")]
        runner_port: Option<u16>,
        /// After `/health` returns 200, spawn a detached
        /// `smix runner supervise` sidecar and record its pid in the
        /// device's ledger, beside the runner. `smix runner down` cascades a
        /// SIGTERM to the sidecar before tearing down xcodebuild.
        /// Sidecar log at `.smix/runner/supervise-<UDID>.log`.
        #[arg(long = "supervise", default_value_t = false)]
        supervise: bool,
        /// Apple developer team id, for a physical device.
        ///
        /// Discovered from this machine's signing identities when
        /// omitted. Needed only when several teams could sign, which is
        /// a question smix refuses to answer for you.
        #[arg(long)]
        team: Option<String>,
        /// Keep the app where it is: foreground it instead of
        /// relaunching it.
        ///
        /// **Reach for this when the runner died mid-session and you
        /// are several screens deep.** Bringing the runner back up
        /// restarts the target app by default, so the navigation is
        /// gone and the next step fails against a splash screen —
        /// somebody re-walked three or four screens a dozen times in an
        /// afternoon before finding this flag, because the text here
        /// described the problem without saying it was also the answer.
        ///
        /// Same meaning as `smix run --no-launch`, which has had it for
        /// longer.
        #[arg(long = "no-launch", default_value_t = false)]
        no_launch: bool,
        /// Cycle a runner of ours whose session has stopped working,
        /// instead of reporting it as already up.
        ///
        /// `/health` says the runner's HTTP server is answering; it
        /// cannot see the app binding, so reinstalling the app leaves a
        /// runner that answers 200 and drives nothing — and this command,
        /// reading only that, used to say "already up" and return
        /// success. Without this flag it now says no and names the fix;
        /// with it, it runs the fix: the same in-place cycle as
        /// `smix runner cycle`, seconds, no xcodebuild restart.
        ///
        /// A runner recorded for another device, or not recorded at all, is
        /// refused either way; `runner down --include-unrecorded` is that
        /// separate decision.
        #[arg(long = "force", default_value_t = false)]
        force: bool,
        /// Android: also replace a runner a live process other than this
        /// one is holding — one that was read; an unreadable one is refused.
        ///
        /// `--force` is not this. It means "cycle a runner of ours whose session has stopped
        /// working", and the case here is a runner that is working fine and belongs to somebody
        /// else. An Android device has one runner, so bringing ours up ends theirs; without this
        /// flag that is refused and their command line is printed instead.
        #[arg(long = "take-over", default_value_t = false)]
        take_over: bool,
    },
    /// Stop the runner (SIGINT-first to avoid the crash-report dialog).
    Down {
        /// Which runner to stop. Read from `--device` when that is given;
        /// iOS when neither is. `android` needs `--device` too: adb
        /// commands must name their device, or they act on whichever one
        /// happens to be attached.
        #[arg(long, value_enum)]
        platform: Option<RunPlatform>,
        /// The device whose runner to stop: an adb serial, a simulator, or
        /// an alias, positional as `runner up` takes it or as `--device`.
        /// The port is the one this device's runner is recorded on.
        #[arg(value_name = "DEVICE", conflicts_with = "device")]
        device_pos: Option<String>,
        /// The device, named rather than positional. See `device_pos`.
        #[arg(long)]
        device: Option<String>,
        /// Also stop a runner on this port that this workspace has no
        /// record of.
        ///
        /// Off by default: an unrecorded runner may belong to another
        /// session, and ending one by accident is how a sweep once took
        /// out somebody else's work. `runner up` refuses such a port for
        /// the same reason — this flag is the sanctioned way through,
        /// and it is a sentence somebody says rather than something that
        /// happens.
        #[arg(long = "include-unrecorded", default_value_t = false)]
        include_unrecorded: bool,
        /// Also end a runner on a device a live process other than this
        /// one is driving — one that was read; an unreadable one is refused.
        ///
        /// Without the flag, a device somebody else is driving is refused and their command
        /// line is printed. On Android this is the device's only runner -- one instrumentation
        /// package, one device-side port -- so there is no version that ends only ours. This
        /// is not `--include-unrecorded`, which means "one the ledger does not know about";
        /// the case here is one the ledger knows perfectly well and says is not yours.
        #[arg(long = "take-over", default_value_t = false)]
        take_over: bool,
        /// Which runner's port, when it is not the default.
        ///
        /// `runner up` has taken this flag all along and `down` did
        /// not, reading `SMIX_RUNNER_PORT` instead. So the obvious
        /// pairing — up with `--runner-port N`, down with the same —
        /// failed the argument parse, and a teardown written that way
        /// left the runner running. Ours did, in the e2e written to
        /// prove this very release: the check passed, the process
        /// outlived it, and `|| true` on the cleanup line meant nothing
        /// said so.
        #[arg(long)]
        runner_port: Option<u16>,
    },
    /// Hold a port forward open to a physical device. Runs in the
    /// foreground until killed.
    ///
    /// `runner up` spawns this for a physical device; it is documented
    /// because a process that appears in `ps` and in the device ledger
    /// should be findable, not a mystery.
    Forward {
        /// Device UDID.
        device: String,
        /// Port, the same on both sides.
        #[arg(long, default_value_t = smix_runner_wire::DEFAULT_IOS_RUNNER_PORT)]
        port: u16,
    },
    /// Remove the Android instrumentation package `runner up` installed.
    ///
    /// Android only: the iOS runner is not installed as a standalone
    /// package, it is launched by xcodebuild and leaves nothing behind.
    Uninstall {
        /// Which platform. Only `android` is meaningful here.
        #[arg(long, value_enum, default_value_t = RunPlatform::Android)]
        platform: RunPlatform,
        /// Device serial. Required — an unpinned uninstall would reach
        /// whatever is attached.
        #[arg(long)]
        device: String,
    },
    /// Cycle the runner: down + up on the same device/port/bundle.
    /// Preserves the per-udid derived-data directory so the warm re-up
    /// finishes in ~3 s. Errors if the device ledger records no runner on
    /// the port — use `runner up` for a cold start.
    ///
    /// iOS only, and it says so when handed anything else. It took no
    /// device at all until 6.6, which is how it came to read one
    /// platform's records about the other's runner.
    Cycle {
        /// Which platform. iOS only — Android is refused by name
        /// rather than by reading the wrong platform's records.
        #[arg(long, value_enum, default_value_t = RunPlatform::Ios)]
        platform: RunPlatform,
        /// Explicit path to `SmixRunner.xcodeproj`. Same cascade as
        /// `runner up` — see `resolve_runner_project`.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// The runner to cycle, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT")]
        runner_port: Option<u16>,
    },
    /// Attach a supervisor to a running runner: tail its log and
    /// auto-`cycle` on interrupt patterns (`** TEST INTERRUPTED **` /
    /// `SchemeActionResultOperation started unexpectedly`). Foreground
    /// process; SIGINT or SIGTERM cleanly exits. Session persistence
    /// preserves client session ids across each cycle.
    Supervise {
        /// Explicit path to `SmixRunner.xcodeproj` for the cycle
        /// operation. Same cascade as `runner up`.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// The port of the runner to watch. It is how the supervisor
        /// finds its runner in the device ledger: a checkout can drive
        /// several simulators at once, each on its own port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT")]
        runner_port: Option<u16>,
    },
    /// List every session the runner currently tracks.
    /// Reads `POST /session/list`. Useful for post-cycle diagnostics.
    ListSessions {
        /// The runner to ask, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT")]
        runner_port: Option<u16>,
    },
    /// Every smix runner on this machine: its port, its device, and
    /// whether the ledgers know about it.
    ///
    /// Not `list-sessions` (one runner's app sessions): the machine's
    /// runners, ledgers and listening sockets side by side.
    ///
    /// Reads only by default. It never signals a process, and without
    /// `--prune` it never writes a ledger, and always exits 0: a command
    /// meant to be run before touching anything has to be safe to run.
    List {
        /// Delete the rows whose recorded process is gone.
        ///
        /// One explicit write, said out loud, like `--include-unrecorded`.
        ///
        /// Only `process-gone` rows, which are the ones this command can
        /// prove ended: the recorded pid, and the start time that tells
        /// a recycled number from the real process. A row that is merely
        /// not listening is left alone — that is `lease reconcile`'s
        /// question, and it has closes to perform that this does not.
        ///
        /// The ledger decides what `down` may shut down, so dead rows left in
        /// it (a consumer had four) make that rest on a list nobody keeps.
        #[arg(long, default_value_t = false)]
        prune: bool,
    },
    /// Extract the CLI's embedded Swift runner sources into the tree for
    /// them, `~/.local/share/smix/runner-sources/ios/<version>-<digest>/`
    /// — one per set of sources. `smix runner up` does it; this is for
    /// troubleshooting or an air-gapped machine. `--path` extracts there
    /// instead, backing up any tree already there.
    Install {
        /// Destination directory. Defaults to this binary's tree under
        /// `$XDG_DATA_HOME/smix/runner-sources/ios/` (falling back to
        /// `~/.local/share/smix/runner-sources/ios/`).
        #[arg(long)]
        path: Option<PathBuf>,
        /// Extract even when the version file already matches the CLI
        /// version. Useful when the on-disk tree has been manually
        /// edited and you want a clean baseline.
        #[arg(long, default_value_t = false)]
        force: bool,
    },
}
