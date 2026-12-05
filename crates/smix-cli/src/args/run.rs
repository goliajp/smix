use crate::log_sources;
use crate::parse_kv_pair;
use crate::platform::RunPlatform;
use std::path::PathBuf;
/// Output-format enum mirroring [`smix_adapter_maestro::OutputFormat`].
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunOutputFormat {
    Human,
    Json,
    /// JUnit XML output for CI test-report pipelines.
    Junit,
}

impl RunOutputFormat {
    pub(crate) fn to_adapter(self) -> smix_adapter_maestro::OutputFormat {
        match self {
            Self::Human => smix_adapter_maestro::OutputFormat::Human,
            Self::Json => smix_adapter_maestro::OutputFormat::Json,
            Self::Junit => smix_adapter_maestro::OutputFormat::Junit,
        }
    }
}

#[derive(clap::Args, Debug)]
pub(crate) struct RunScriptArgs {
    /// Path to the script yaml file.
    pub(crate) path: PathBuf,
    /// Runner port; unset: SMIX_RUNNER_PORT, the runner smix brought up on --device, its registered runnerPort, 22087 (iOS) / 28080 (Android).
    /// `--runner-port` is accepted too — `smix run` spells it that way.
    #[arg(long, alias = "runner-port")]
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
pub(crate) struct RunArgs {
    /// Path(s) to flow yaml file(s). One or more files can be
    /// listed; the runner is up'd once and reused across all
    /// flows. Per-flow debug-output subdirectory when
    /// `--debug-output` is set (`<dir>/<flow-basename>/step-*.json`).
    /// Exit code = max(per-flow codes). `--fail-fast` aborts the
    /// batch on the first failure.
    #[arg(required = true, num_args = 1..)]
    pub(crate) flows: Vec<PathBuf>,
    /// Device id — registry alias (preferred) or raw UDID. smix is
    /// strict about explicit device id: there is no `--device booted`
    /// fallback. Same `<DEVICE>` form used by `smix sim ...` /
    /// `smix capsule ...`.
    #[arg(long, env = "SMIX_UDID")]
    pub(crate) device: Option<String>,
    /// Additional sims for `--parallel`. Repeatable. The flows are
    /// sharded round-robin across `--device` plus every
    /// `--also-device`; each shard runs as its own single-sim
    /// `smix run`, so a shard is the ordinary sequential path pinned
    /// to one sim. Ignored when `--parallel` is 1.
    #[arg(long = "also-device")]
    pub(crate) also_device: Vec<String>,
    /// Run up to N sims concurrently, sharding the listed flows
    /// across `--device` + `--also-device`. Default 1 = the
    /// single-sim path, byte-identical. Capped at the number of sims
    /// given.
    #[arg(long, default_value_t = 1)]
    pub(crate) parallel: usize,
    /// Distributed run: shard the flows across the nodes in a roster
    /// yaml (each node runs its own simulators; results merge into one
    /// JSON report on stdout, exit = worst of nodes).
    #[arg(long, conflicts_with_all = ["device", "also_device", "parallel"])]
    pub(crate) nodes: Option<PathBuf>,
    /// Bundle id / Android package for `App::foreground` (skipped
    /// with --no-launch). Overridden by `appId:` / `app:` in the
    /// yaml header.
    #[arg(long)]
    pub(crate) bundle_id: Option<String>,
    /// Runner port. Defaults to SMIX_RUNNER_PORT, the live or registered port, then the platform default.
    ///
    /// `--port` is accepted too: the act verbs (`tap`, `find`, `fill`)
    /// spell the same thing that way, and a caller moving between
    /// them met `error: unexpected argument '--port'` with a
    /// suggestion of `--format`. One concept, two spellings, and
    /// nothing said which belonged where.
    #[arg(long, alias = "port", env = "SMIX_RUNNER_PORT", value_parser = clap::value_parser!(u16).range(1..))]
    pub(crate) runner_port: Option<u16>,
    /// Skip the initial foreground call. Use when the app is
    /// already on screen (e.g. launched via `smix sim launch` or
    /// `adb shell am start`). Saves 3-5s cold-start latency.
    #[arg(long, default_value_t = false)]
    pub(crate) no_launch: bool,
    /// Run with the device's own animation settings instead of
    /// quietening them.
    ///
    /// By default a run asks the device to stop animating first:
    /// Android's three animation scales go to zero, iOS gets Reduce
    /// Motion (XCUITest cannot reach the app's own animation flag,
    /// so that is as far as it goes). Both are read back and the
    /// run refuses if they did not take. When the run ends the
    /// scales are put back to what they were, including after an
    /// interrupted run, by the next run on that device; a physical
    /// Android device is left as it is. Pass this when motion is
    /// the subject — recording a demo, or an `assertScreenshot`
    /// baseline whose frames include a transition.
    #[arg(long, default_value_t = false)]
    pub(crate) animations: bool,
    /// Target platform. Left out, it is read from `--device`: an
    /// emulator is Android, a simulator is iOS. Pass it only for a
    /// device the registry cannot classify, or a run with no
    /// `--device` at all.
    #[arg(long, value_enum, env = "SMIX_PLATFORM")]
    pub(crate) platform: Option<RunPlatform>,
    /// Path to `smix-apps.yaml` cross-platform app resolver config.
    /// When the yaml header uses `app: <logicalKey>`, this resolver
    /// maps to platform-specific bundle id / Android package.
    #[arg(long, env = "SMIX_APPS_CONFIG")]
    pub(crate) apps_config: Option<PathBuf>,
    /// Env var for yaml `${NAME}` interpolation. Repeatable:
    /// `--env A=1 --env B=2`. Wins over inherited process env
    /// (which is the fallback). Matches maestro `test -e KEY=VAL`
    /// semantics. VALUE may contain `=`. A bare `--env KEY` takes the
    /// value of this process's `KEY`: for secrets, which a command
    /// line shows to every process on the machine (with `--host` the
    /// variable is sent over too).
    #[arg(long = "env", value_parser = parse_kv_pair, action = clap::ArgAction::Append)]
    pub(crate) env: Vec<(String, String)>,
    /// Directory for debug artifacts: `step-<n>-<verb>.json` as each
    /// step ends (its outcome and `wallMs`), `step-<n>-fail.png` and
    /// `step-<n>-fail.tree.json` for a step that failed, and
    /// `run-summary.json` at the end — every step's time with the
    /// phases inside it (find / settle / touch, launch / appear) and
    /// the sub-steps under the step that ran them, plus the time
    /// before the first step and after the last. With several flows,
    /// one subdirectory per flow.
    #[arg(long = "debug-output")]
    pub(crate) debug_output: Option<PathBuf>,
    /// Verbose logging (debug-level tracing on adapter/sdk/driver
    /// crates).
    #[arg(long, default_value_t = false)]
    pub(crate) verbose: bool,
    /// Output format. `human` (default): unchanged. `json`: emits a
    /// single top-level JSON object on stdout at exit summarizing
    /// the run + any terminal ExpectationFailure.
    #[arg(long, value_enum, default_value_t = RunOutputFormat::Human)]
    pub(crate) format: RunOutputFormat,
    /// Send `App-Activate: true` header on every runner request so
    /// the iOS runner calls `.activate()` on the resolved target
    /// before each operation. Auto-recovers from cases where a
    /// briefly-foregrounded other app (Preferences / an OS preview)
    /// latched XCUITest's implicit app-under-test to the wrong
    /// bundle. Costs ~50-100ms per request; opt-in.
    #[arg(long, default_value_t = false)]
    pub(crate) activate: bool,
    /// Batch semantics. Default: run all listed flows sequentially,
    /// exit code = max(per-flow codes). `--fail-fast`: abort the
    /// batch after the first flow that exits non-zero.
    #[arg(long, default_value_t = false)]
    pub(crate) fail_fast: bool,
    /// Per-flow retry count. Default 1 = one attempt only.
    /// `--retry 2` = up to 2 attempts per flow; if the first fails
    /// and the second succeeds, the flow's exit code is that of the
    /// second.
    /// Each attempt is recorded in `~/.local/share/smix/flow-attempts.json`
    /// with status + errorClass + wallMs + any `.ips` that
    /// appeared during the attempt (attribution vs whole-batch).
    /// `smix diagnostic dump` reads that file and surfaces the
    /// attribution table under a `recent flows` section.
    #[arg(long = "retry", default_value_t = 1)]
    pub(crate) retry: u32,
    /// Append an implicit `expect.signal { regex }` step to the end
    /// of each flow. The `--timeout` value is used as the timeout
    /// (default 8000ms).
    #[arg(long = "await-signal")]
    pub(crate) await_signal: Option<String>,
    /// Prepend an implicit `expect.signal { regex, timeoutMs }`
    /// step at the START of the flow, blocking until the regex is
    /// observed in the metro log tail. Symmetric to
    /// `--await-signal`. Requires `--metro-log-url` also set.
    /// Useful when a visual/perf gate prelaunches the app and must
    /// wait for a bootstrap-ready signal before the flow starts.
    #[arg(long = "gate-signal")]
    pub(crate) gate_signal: Option<String>,
    /// Timeout in ms for `--gate-signal`. Default 60000. Zero
    /// disables the timeout (waits forever).
    #[arg(long = "gate-signal-timeout", default_value_t = 60_000)]
    pub(crate) gate_signal_timeout_ms: u64,
    /// Append an implicit `expectLogClean` step to the end of each
    /// flow. Emits an ExpectationFailure if any non-allowlisted log
    /// entry has been observed during the run (allowlist from
    /// `.smix/config.yaml` `metroLog.allowlist`).
    #[arg(long = "expect-log-clean", default_value_t = false)]
    pub(crate) expect_log_clean: bool,
    /// Metro log source URL, overrides `.smix/config.yaml` `metroLog.url`:
    /// `ws://127.0.0.1:8081/logs` for expo/metro, or `file:///path/to/log`
    #[arg(long = "metro-log-url")]
    pub(crate) metro_log_url: Option<String>,
    /// Signal sources for `expect: { signal }`: the app's log, log files
    #[command(flatten)]
    pub(crate) log_sources: log_sources::LogSources,
    /// Path to a fixture registry JSON file. Enables the
    /// `- fixture: <id>` yaml verb.
    #[arg(long = "fixture-registry")]
    pub(crate) fixture_registry: Option<PathBuf>,
    /// Type into whatever holds focus, skipping a11y-focus
    /// resolution, for `inputText` / `fill`. For RN apps whose
    /// hidden `<TextInput>` the a11y tree cannot address — the
    /// case where the default path finds nothing to tap.
    #[arg(long = "force-key-events", default_value_t = false)]
    pub(crate) force_key_events: bool,
    /// Longest a tap, double tap or long press waits for its target
    /// to stop moving before failing (default 3000). A target still
    /// moving at the limit fails the step rather than being touched
    /// where it was.
    #[arg(long = "settle-max-ms", value_parser = clap::value_parser!(u64).range(0..=60_000))]
    pub(crate) settle_max_ms: Option<u64>,
    /// Readings in a row (100 ms apart) that must put the target in
    /// the same place before it is touched, counting the one it was
    /// found in (default 2). 1 touches it where it was first found.
    #[arg(long = "settle-frames", value_parser = clap::value_parser!(u32).range(1..=20))]
    pub(crate) settle_frames: Option<u32>,
    /// End a wait for an element (`extendedWaitUntil`, `waitFor`)
    /// once the screen has not changed for this long and the element
    /// is still not on it, rather than running its whole timeout. A
    /// screen that does not move while the app waits on a server
    /// fails too, so set it above the longest such wait. Off when
    /// absent.
    #[arg(long = "give-up-when-still-ms", value_parser = clap::value_parser!(u64).range(500..=600_000))]
    pub(crate) give_up_when_still_ms: Option<u64>,
    /// Disable auto-annotate on `--debug-output` fail-PNG (default:
    /// annotate with a red circle + step summary text label at the
    /// top of the screenshot). Use when downstream tooling expects
    /// raw screenshot pixels.
    #[arg(long = "no-fail-annotate", default_value_t = false)]
    pub(crate) no_fail_annotate: bool,
    /// Parse-only gate. Reads every listed flow yaml, resolves any
    /// `runFlow:` includes, and reports parse / include errors.
    /// Does not connect to a runner, does not need a simulator, and
    /// does not execute any step. Exit 0 on clean parse across
    /// every flow; non-zero on the first error, listing all
    /// remaining flows unparsed. Suitable for CI pre-flight.
    ///
    /// Accepts `--dry-run` as an equivalent alias (idiomatic in
    /// most CLI tools).
    #[arg(long = "check", alias = "dry-run", default_value_t = false)]
    pub(crate) check: bool,
}
