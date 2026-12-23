use crate::platform::RunPlatform;
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub(crate) enum RunnerAction {
    /// Start the runner on a device; blocks until /health answers.
    Up {
        /// The device to bring the runner up on, by UDID, serial or registry alias.
        #[arg(long)]
        device: String,
        /// Which runner to bring up: `ios` (XCUITest via xcodebuild) or
        /// `android` (the instrumentation APK). A registered device's own
        /// kind decides when this is left out; an unregistered one is
        /// Android when it is an `emulator-<port>` serial and iOS otherwise. One
        /// that is not the device's is a usage error.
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
        app: Option<String>,
        /// Explicit path to `SmixRunner.xcodeproj`. Wins over
        /// `$SMIX_RUNNER_PROJECT` env and the install-shipped default
        /// under `~/.local/share/smix/runner-sources/ios/`. See resolve_runner_project
        /// cascade in runner.rs.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// Bind the runner to an explicit port. Priority (high → low):
        /// this flag → `SMIX_RUNNER_PORT` → the device's registered
        /// `runnerPort` (`smix sim register --runner-port`) → 22087 on iOS, 28080 on
        /// Android. Two sims registered with distinct ports can run their own runner
        /// concurrently without collision.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
        /// When this command starts the runner (one that is already up and
        /// healthy is kept as it is), spawn a detached
        /// `smix runner supervise` sidecar after `/health` returns 200 and record its pid in the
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
        /// What the runner's bundle ids start with on a physical iPhone:
        /// `com.example.team` signs it as `com.example.team.SmixRunner`
        /// and `com.example.team.SmixRunnerUITests`, ids of the signing
        /// team's own, so it installs beside a runner another team
        /// signed. Priority: this flag, then the device's registered one
        /// (`smix sim register --runner-bundle-prefix`), then the
        /// project's `dev.smix`. Refused for a simulator or an Android
        /// device, whose runners are not signed.
        #[arg(long = "runner-bundle-prefix", value_parser = smix_simctl::registry::runner_bundle_prefix)]
        runner_bundle_prefix: Option<String>,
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
        /// happens to be attached. One that is not the device's is a usage
        /// error.
        #[arg(long, value_enum)]
        platform: Option<RunPlatform>,
        /// The device whose runner to stop: an adb serial, a simulator, or
        /// an alias. The port is the one this device's runner is recorded on.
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
        /// The runner to stop, by its port, when no `--device` names it;
        /// `SMIX_RUNNER_PORT` names it the same way, and the command says
        /// when it took the port from there. Beside `--device` a typed
        /// port has to be that device's runner's. With neither a device
        /// nor a port nothing is stopped: the whole machine is `smix down`.
        #[arg(long, env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
        /// Set after parsing: the port is `SMIX_RUNNER_PORT`'s, not one
        /// typed on the command line.
        #[arg(skip)]
        runner_port_from_env: bool,
    },
    /// Hold a port forward open to a physical device. Runs in the
    /// foreground until killed.
    ///
    /// `runner up` spawns this for a physical device; it is documented
    /// because a process that appears in `ps` and in the device ledger
    /// should be findable, not a mystery.
    ///
    /// No --json: it stays in the foreground until killed, so it has no result to print.
    Forward {
        /// Device UDID.
        #[arg(long)]
        device: String,
        /// The port on the device; the same port is opened on this machine.
        #[arg(long = "device-port", default_value_t = smix_runner_wire::DEFAULT_IOS_RUNNER_PORT)]
        device_port: u16,
    },
    /// Take the runner `runner up` installed off the device.
    ///
    /// On Android it is one package. On a simulator it is two apps,
    /// `dev.smix.SmixRunner` and `dev.smix.SmixRunnerUITests.xctrunner`, and
    /// a runner recorded there is stopped first. What is not there is said
    /// and is no failure. On a physical iPhone or iPad this is refused.
    Uninstall {
        /// Which platform, for a device nothing says it of; one that is not
        /// the device's is a usage error.
        #[arg(long, value_enum)]
        platform: Option<RunPlatform>,
        /// The device. Required — an unpinned uninstall would reach
        /// whatever is attached.
        #[arg(long)]
        device: String,
    },
    /// Restart the runner on the same device, port and bundle. A runner that
    /// answers restarts in place and keeps its process and supervisor;
    /// otherwise it is stopped and started again through xcodebuild, with a
    /// new supervisor when it had one, from the derived data of the device,
    /// in ~3 s. Errors if the device ledger records no runner on
    /// the port — use `runner up` for a cold start.
    ///
    /// On Android the instrumentation is stopped and started again in a new
    /// process, and the app it was brought up for comes to the front without
    /// being relaunched. A runner that was not stopped is not started again,
    /// and none is while another device's running runner is recorded on the
    /// port.
    Cycle {
        /// Which platform, for a device nothing says it of; one that is not
        /// the device's is a usage error, and so is `android` with no device.
        #[arg(long, value_enum)]
        platform: Option<RunPlatform>,
        /// The device whose runner to cycle; its recorded port is used.
        #[arg(long)]
        device: Option<String>,
        /// Explicit path to `SmixRunner.xcodeproj`. Same cascade as
        /// `runner up` — see `resolve_runner_project`.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// The runner to cycle, by its port. Beside `--device` it has to be
        /// the port that device's runner is recorded on.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
        /// Set after parsing: the port is `SMIX_RUNNER_PORT`'s, not one
        /// typed on the command line.
        #[arg(skip)]
        runner_port_from_env: bool,
    },
    /// Attach a supervisor to a running runner: `cycle` it when three probes
    /// of its port in a row fail and, on iOS, when its log shows an interrupt
    /// (`** TEST INTERRUPTED **` /
    /// `SchemeActionResultOperation started unexpectedly`). Foreground
    /// process; SIGINT or SIGTERM cleanly exits. Session persistence
    /// preserves client session ids across each cycle.
    ///
    /// No --json: it stays in the foreground until stopped, so it has no result to print.
    Supervise {
        /// The device whose runner to watch, as its own ledger records it.
        /// The supervisor looks before each probe (every 10 s) and each
        /// cycle, and ends without asking the port anything once that
        /// runner is gone from the ledger, replaced or on another port, its
        /// ledger cannot be read, or another device's running runner or
        /// forward is recorded on its port; before a cycle, also when another
        /// device's ledger cannot be read.
        #[arg(long)]
        device: Option<String>,
        /// Explicit path to `SmixRunner.xcodeproj` for the cycle
        /// operation. Same cascade as `runner up`.
        #[arg(long = "runner-project", env = "SMIX_RUNNER_PROJECT")]
        runner_project: Option<PathBuf>,
        /// The runner to watch, by its port, when no `--device` names it.
        /// Beside `--device` it has to be the port that device's runner is
        /// recorded on.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
        /// Set after parsing: the port is `SMIX_RUNNER_PORT`'s, not one
        /// typed on the command line.
        #[arg(skip)]
        runner_port_from_env: bool,
    },
    /// Extract the runner sources this smix carries into the tree for them,
    /// `~/.local/share/smix/runner-sources/<platform>/<version>-<digest>/`
    /// — one per set of sources. `smix runner up` does it; this is for
    /// troubleshooting or an air-gapped machine. `--path` extracts the iOS
    /// ones there instead, backing up any tree already there.
    Install {
        /// Whose sources: `ios` (the Swift runner) or `android` (the Kotlin
        /// one).
        #[arg(long, value_enum, default_value = "ios")]
        platform: RunPlatform,
        /// Destination directory, for the iOS sources. Defaults to this binary's tree under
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
