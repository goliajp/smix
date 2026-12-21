//! The command line as clap reads it; each group of subcommands has its own file.

mod act;
mod authoring;
mod capsule;
mod machine;
#[cfg(test)]
pub(crate) mod parsed;
mod run;
mod runner;
mod sim;
mod typing;
mod values;
pub(crate) use act::*;
pub(crate) use authoring::*;
pub(crate) use capsule::*;
pub(crate) use machine::*;
pub(crate) use run::*;
pub(crate) use runner::*;
pub(crate) use sim::*;
pub(crate) use typing::*;
pub(crate) use values::{Unsaid, parse_kv_pair, parse_on_off, parse_runner_port};

use crate::crown_cmd;
use crate::describe_cmd;
use crate::drag_cmd;
use crate::fence;
use crate::hover_cmd;
use crate::lease_cmd;
use crate::pinch_cmd;
use crate::runner_target;
use crate::swipe_cmd;
use crate::window_cmd;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "smix",
    about = "AI-native automation for iOS / Android simulators, emulators and registered devices",
    version = concat!(env!("CARGO_PKG_VERSION"), " (", env!("SMIX_COMMIT"), ")"),
    long_about = r#"smix — AI-native automation for iOS / Android simulators, emulators and registered devices.

What smix is:
  · A single tool that owns the full sim/emulator lifecycle (boot →
    capsule → flow → teardown).
  · A pinned-device model: every command names its device with
    `--device` (an alias from this machine's registry — `smix sim list` —
    or a raw UDID). There is no
    `--device booted` fallback; ambiguity is a bug, not a feature.
  · A three-layer architecture: sense (tree / find / OCR / popups) and
    act (tap / fill / swipe / press-key) are core flat capabilities;
    decide lives in driver impls.
  · One flow dialect: maestro-format yaml plus smix-native extensions
    (ocrText / anchorRelative / fallback / cross-platform `app:`).
    Run via `smix run flow.yaml`.
  · AI-readable failures: every error carries visibleElements +
    suggestions + code, not just a stack trace.

What smix is NOT:
  · Not a build tool. smix does not build the app under test; you build,
    smix installs + drives.
  · Not a maestro wrapper. We read maestro's yaml format because flow
    files are portable, not because we are bound to its product surface.

Quick start:
  smix sim boot --device <DEVICE>            # boot a registered sim/emulator
  smix runner up --device <DEVICE> --app <APP>  # start the runner (XCUITest
                                             # on iOS, instrumentation on Android)
  smix run flow.yaml --device <DEVICE>       # execute a flow
  smix find --device <DEVICE> id:<a11y-id>   # ad-hoc probe (one-shot)
  smix tree --device <DEVICE> --json         # inspect current a11y tree
  smix runner down --device <DEVICE>         # teardown

Subcommand categories:
  Environment:
    doctor, sim, runner, capsule, down

  Flow execution:
    run             (maestro-format yaml flow)

  Live probes (require a running runner):
    tap, find, wait-for, fill, press-key, scroll, hide-keyboard,
    tree, describe, system-popups

Documentation:
  - Quickstart:         docs/ai-guide/01-quickstart.md
  - CLI reference:      docs/ai-guide/05-cli.md
  - Cookbook:           docs/ai-guide/08-cookbook.md
  - Errors + remedies:  docs/ai-guide/07-errors.md

Sim safety hook:
  Bare `xcrun simctl <verb>` is BLOCKED for mutating verbs (read-only
  `simctl list` is allowed). Use typed `smix sim ...` subcommands or
  `smix sim exec --device <DEVICE> ...` for passthrough. The hook requires an
  explicit device id — there is no 'booted' / blanket selector.
"#
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) cmd: Cmd,
    /// The task this command works for: what it boots or brings up is
    /// recorded as that task's, for `smix status` and cleanup.
    #[arg(long, global = true, env = "SMIX_OWNER")]
    pub(crate) owner: Option<String>,
    /// Run the command on this machine, over ssh (`mini2`, `user@host`):
    /// files it reads are sent there first, files it writes come back.
    #[arg(long, global = true, env = "SMIX_HOST")]
    pub(crate) host: Option<String>,
}

#[allow(
    clippy::large_enum_variant,
    reason = "Clap constructs a single command per invocation; Run holds its parsed flags inline"
)]
#[derive(Subcommand, Debug)]
pub(crate) enum Cmd {
    /// Every device running on this machine and every one smix keeps a
    /// ledger for: owner, booted by smix or not, holder, runner, memory.
    ///
    /// A row whose device is off, whose holder has exited and whose ledger's
    /// `heartbeatAt` is more than 5 days old is counted, not listed; `--all`
    /// lists it.
    Status {
        /// One device, by UDID, serial or registry alias: who answers for
        /// it (`owner`), who holds it, its runner and the runner's sessions.
        #[arg(long, conflicts_with = "all")]
        device: Option<String>,
        /// Also the rows the default view only counts.
        #[arg(long)]
        all: bool,
        /// One object: `devices`, `runners`, `hidden` and `ok`.
        #[arg(long)]
        json: bool,
    },
    /// Close what one owner (`--owner` / `SMIX_OWNER`) brought up — its
    /// runners, recordings, forwards and the devices it booted — by the
    /// graceful path; leave everything else and say why.
    Cleanup {
        /// List what would be closed, and close nothing.
        #[arg(long)]
        dry_run: bool,
        /// Instead: close the devices smix booted that nobody holds and no
        /// command has touched for `SMIX_IDLE_DEVICE_SECS` (30 min).
        #[arg(long)]
        orphans: bool,
    },
    /// Say whether this machine can drive anything yet, and if not, what
    /// to run next. `--json` for the same verdict in machine form.
    Doctor {
        /// Emit the verdict as JSON instead of prose.
        #[arg(long)]
        json: bool,
        /// The runner to ask, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
    },
    /// Perf regression gate: measure the in-process corpus, compare
    /// against the committed baseline, and fail on a >5% slowdown or a
    /// metric that stopped being measured. The absolute `perf_gate`
    /// ceilings catch a spike; this catches slow drift under them.
    Bench {
        /// Overwrite the committed baseline with this run's measurement
        /// instead of comparing against it.
        #[arg(long = "update-baseline", default_value_t = false)]
        update_baseline: bool,
        /// Read the "current" measurement from a JSON file instead of
        /// measuring. For tests and CI reproduction; skips the
        /// machine-sensitive measurement.
        #[arg(long = "current-file")]
        current_file: Option<std::path::PathBuf>,
        /// Baseline JSON to compare against. Defaults to the committed
        /// `crates/smix-cli/bench/baseline.json`.
        #[arg(long = "baseline-file")]
        baseline_file: Option<std::path::PathBuf>,
    },
    /// Runtime observability commands. `dump` pretty-prints the
    /// runner's recent subprocess ring buffer + open sessions + sim
    /// health so a failed flow can be diagnosed without a new smix
    /// patch.
    Diagnostic {
        #[command(subcommand)]
        action: DiagnosticAction,
    },
    /// Manage simulators. `<DEVICE>` = explicit UDID, or an alias /
    /// deviceName in the workspace's `.smix` registry (env SMIX_SIMS_JSON
    /// overrides discovery).
    Sim {
        #[command(subcommand)]
        action: SimAction,
    },
    /// Manage the runner session (XCUITest on iOS, instrumentation on Android).
    Runner {
        #[command(subcommand)]
        action: RunnerAction,
    },
    /// Tear down every smix-owned residual process and recycle registered
    /// sims (per-UDID; never touches a sim the registry does not hold).
    Down {
        /// The runner this sweep stops first, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT", value_parser = crate::args::parse_runner_port)]
        runner_port: Option<u16>,
    },
    /// Judge a shell command before it runs; the plugin's hooks call this.
    Guard {
        #[command(subcommand)]
        action: fence::GuardAction,
    },
    /// The device ledger: who holds a device, what they left open, and
    /// closing it gracefully when they are gone.
    Lease {
        #[command(subcommand)]
        action: lease_cmd::LeaseAction,
    },
    /// Record the device screen. The recording is written into the device
    /// ledger, so it survives the process that started it and can be
    /// closed gracefully if that process dies.
    Record {
        #[command(subcommand)]
        action: RecordAction,
    },
    /// End-to-end capsule bring-up / tear-down: headless boot, capture,
    /// and runner start with `--record`. The guard rejects a windowed
    /// session by default; pass `--soft` to accept the soft-capsule
    /// fallback.
    Capsule {
        #[command(subcommand)]
        action: CapsuleAction,
    },
    /// Host-resolve and dispatch a tap on the running runner. Reads
    /// `SMIX_RUNNER_PORT` env (default 22087). Selector shorthand:
    /// `id:<a11y-id>` / `text:<plain>` / `label:<acc-label>` / `role:<role>`.
    Tap(TapArgs),
    /// Boolean existence probe (POST /find). Prints `exists=<bool>`.
    /// Same selector shorthand as `smix tap`.
    Find(FindArgs),
    /// Poll `/find` every 250ms until the selector resolves or
    /// `--timeout-ms` expires. Mirrors SDK `App::wait_for` semantics; useful in
    /// shell loops driving the runner from outside Rust.
    WaitFor(WaitForArgs),
    /// Type text into the matched field. Equivalent to the flow yaml
    /// `inputText:` verb. Selector shorthand same as `smix tap`.
    Fill(FillArgs),
    /// Empty the matched field, or the focused one, and read it back.
    /// Selector shorthand same as `smix fill`.
    Clear(ClearArgs),
    /// Press a key by name: `return`, `delete`, `back`, `home`,
    /// `volume up`, maestro's `Enter` / `Backspace`, the arrows and the
    /// rest. Case, spaces, `_` and `-` do not matter; an unknown name is
    /// refused with the whole list. `back` is the flow's `back`: system
    /// back on Android, the navigation bar's back on iOS, and it fails
    /// when nothing went back.
    ///
    /// On an iPhone or iPad tab, return and shift+tab are read until the
    /// focus moves; a focus that did not move is no failure of the key, whose
    /// effect is the app's, and the result says what stayed focused. A back
    /// whose runner saw no change until its deadline (`gaveUp`) cannot tell
    /// a press that went nowhere from nothing to go back to.
    PressKey(PressKeyArgs),
    /// Swipe once across the middle of the screen. `--direction` is the
    /// way the finger moves — `up` drags the content up, so what is below
    /// comes into view — as in a flow's `swipe: { direction }`.
    /// Direction: `up` / `down` / `left` / `right`.
    ///
    /// `scroll` takes the same words with the other meaning: there the
    /// direction is which way to look for the element it stops at.
    Swipe(swipe_cmd::SwipeArgs),
    /// Pinch with two fingers about an element's centre or a point.
    ///
    /// `smix pinch id:player --from 1 --to 3` zooms in threefold;
    /// `--from 3 --to 1` zooms back out. `point:50%,50%` pinches about a
    /// point, for a screen with nothing nameable there. `--pan 0,-0.2`
    /// drags both fingers a fifth of the screen up before they lift. A
    /// finger that would leave the screen is refused, never clipped.
    Pinch(pinch_cmd::PinchArgs),
    /// Turn the Digital Crown of an Apple Watch or Apple Vision Pro:
    /// `smix rotate-crown 1` turns it once, `-0.5 --velocity 2` half back.
    RotateCrown(crown_cmd::CrownArgs),
    /// Press and hold an element or a point: `smix long-press id:row`,
    /// `smix long-press point:50%,50% --duration-ms 1500` on a home screen.
    LongPress(drag_cmd::LongPressArgs),
    /// Press, hold, move and lift as one touch: `smix drag id:widget
    /// point:50%,8%` carries a launcher widget to the Remove target. Each
    /// end is `<kind>:<value>` or `point:X%,Y%`.
    Drag(drag_cmd::DragArgs),
    /// Rest a mouse pointer on an element, or take it off the app.
    ///
    /// `smix hover id:row_settings` moves the pointer onto the element's
    /// centre with mouse events, which a desktop window's hover styles
    /// answer and a tap does not; `smix hover --away` takes it off the app,
    /// so nothing stays hovered. Android only: iOS refuses by name.
    Hover(hover_cmd::HoverArgs),
    /// Resize the app's desktop window, then read its size back.
    ///
    /// `smix window-size 839x768` sets the window in front (or `--app`'s)
    /// to 839 by 768 dp, caption bar included, and fails naming the size it
    /// reads back at when the app or the system keeps another. Android
    /// only: iOS refuses by name.
    WindowSize(window_cmd::WindowSizeArgs),
    /// Swipe until the selector's target is wholly in view — the same
    /// loop `scrollUntilVisible` runs, with its defaults (100% visible,
    /// 20 s). Direction: `up` / `down` / `left` / `right`.
    Scroll(ScrollArgs),
    /// Dismiss the soft keyboard if visible.
    HideKeyboard(runner_target::RunnerTarget),
    /// Print the runner's current a11y tree. `--json` emits
    /// wire JSON; default emits an indented text outline.
    Tree(TreeArgs),
    /// Print the runner's high-level ScreenDescription: the visible
    /// interactive elements aggregated from the current a11y tree.
    Describe(describe_cmd::DescribeArgs),
    /// Print the runner's current SpringBoard system-popup list.
    SystemPopups {
        /// Emit machine-readable JSON instead of the human outline.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        target: runner_target::RunnerTarget,
    },
    /// Press a button on a SpringBoard system popup. Both ids come from
    /// `smix system-popups` output (popup `id` + one of its buttons'
    /// `id`). Errors when the popup or button no longer exists.
    SystemPopupAction {
        #[command(flatten)]
        popup: PopupActionArgs,
        #[command(flatten)]
        target: runner_target::RunnerTarget,
    },
    /// Run a flow file end-to-end. smix flows are written in a yaml
    /// dialect we share with maestro (so existing flows are reusable),
    /// extended with smix-native selectors (ocr / anchor-relative /
    /// fallback) and cross-platform `app:` resolver.
    ///
    /// The runner (`smix runner up`) must be up first.
    #[command(long_about = "\
Run a flow file end-to-end on the connected sim/emulator.

A smix flow is a yaml document with two parts: a header (app id / logical \
key) and an ordered list of steps. smix accepts the maestro yaml format \
plus smix-native extensions (ocrText / anchorRelative / fallback selectors, \
cross-platform `app:` resolver via smix-apps.yaml).

Prerequisites:
  1. Sim / emulator booted with a known device id (registry alias or UDID)
  2. Runner up (`smix runner up --device <DEVICE> --app <APP>`)
  3. App installed + (optionally) launched

Common invocations:
  # iOS (capsule default port 22087)
  smix run --device ios-17 flow.yaml

  # Android (Kotlin runner on adb-forwarded :28080)
  smix run --device emulator-5554 --platform android \\
      --apps-config smix-apps.yaml --runner-port 28080 flow.yaml

  # Skip auto-foreground (app already on screen)
  smix run --device <DEVICE> --no-launch flow.yaml

Exit codes:
  0  success
  1  the flow file, or a file it names, could not be read
  2  usage error: the command line was refused before anything ran
  3  a flow step failed at runtime
  4  the flow file is invalid (YAML, unknown key or value, runFlow cycle)
  6  no runner answered on the runner port (not up / wrong port)
  7  somebody else holds the device or its lease scope

Documentation: docs/ai-guide/05-cli.md
")]
    Run(RunArgs),
    /// Static maestro → smix yaml codemod. Renames verbs to smix
    /// canonical form (tapOn → tap, extendedWaitUntil → expect +
    /// timeoutMs, retry.max → retry.maxRetries, etc.) and strips
    /// deprecated arg forms. Unknown verbs are preserved verbatim with
    /// a WARN line to stderr.
    ///
    /// Modes:
    ///   smix migrate                        — read stdin, write stdout
    ///   smix migrate flow.yaml              — read file, write stdout
    ///   smix migrate --in-place a.yaml ...  — rewrite files in place
    ///
    /// Comments, copyright headers, and blank lines survive the
    /// rewrite byte-identical (the codemod is line-based; only the
    /// verb and argument-key portions of step lines are modified).
    Migrate {
        /// One or more input yaml paths. When empty, reads from stdin.
        #[arg(num_args = 0..)]
        paths: Vec<PathBuf>,
        /// Rewrite each input file in place. A parse failure on any
        /// one file leaves that file untouched; other files still get
        /// rewritten. Overall exit != 0 if any file failed. Not
        /// allowed when reading from stdin.
        #[arg(long, default_value_t = false)]
        in_place: bool,
    },
    /// Annotate a PNG with circle / arrow / text / box / line
    /// primitives. Mini-DSL per annotation:
    ///
    ///   kind ',' key:value (',' key:value)*
    ///
    /// Examples:
    ///   smix annotate in.png out.png \\
    ///     --annotate "circle,at:100_100,color:red,radius:40" \\
    ///     --annotate "arrow,from:10_10,to:200_200,color:blue" \\
    ///     --annotate "text,at:50_50,content:hello,color:green,size:24"
    ///     --font /path/to/font.ttf
    Annotate {
        /// Input PNG path.
        input: PathBuf,
        /// Output PNG path.
        output: PathBuf,
        /// One or more annotation specs (see mini-DSL above).
        #[arg(long = "annotate", num_args = 1..)]
        annotations: Vec<String>,
        /// PNG compression preset: `fast`, `balanced` (default),
        /// `aggressive`.
        #[arg(long, default_value = "balanced")]
        compression: String,
        /// TTF font path (required for text annotations).
        #[arg(long)]
        font: Option<PathBuf>,
    },
    /// Authoring subcommands. Compose yaml against a live sim:
    /// suggest selectors matching a partial spec, capture or diff
    /// a11y tree baselines for visual gates.
    Authoring {
        #[command(subcommand)]
        action: AuthoringAction,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authoring_propose_parses_flow_bundle_out() {
        let cli = parsed::cli([
            "smix",
            "authoring",
            "propose",
            "corrupt.yaml",
            "--bundle-dir",
            "bundle-dir",
            "-o",
            "amended.yaml",
        ])
        .unwrap();
        let Cmd::Authoring {
            action:
                AuthoringAction::Propose {
                    flow,
                    bundle_dir,
                    output,
                },
        } = cli.cmd
        else {
            panic!("expected authoring propose")
        };
        assert_eq!(flow, std::path::PathBuf::from("corrupt.yaml"));
        assert_eq!(bundle_dir, std::path::PathBuf::from("bundle-dir"));
        assert_eq!(output, std::path::PathBuf::from("amended.yaml"));
    }

    #[test]
    fn exec_parses_hyphen_args_verbatim() {
        let cli = parsed::cli([
            "smix",
            "sim",
            "exec",
            "--device",
            "02",
            "status_bar",
            "override",
            "--time",
            "9:41",
        ])
        .unwrap();
        let Cmd::Sim {
            action: SimAction::Exec { device, verb, args },
        } = cli.cmd
        else {
            panic!("expected sim exec");
        };
        assert_eq!(device, "02");
        assert_eq!(verb, "status_bar");
        assert_eq!(args, ["override", "--time", "9:41"]);
    }

    #[test]
    fn sim_launch_takes_the_app_expected_in_front() {
        let cli = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
            "--front",
            "com.apple.Preferences",
        ])
        .expect("parse sim launch with --front");
        let Cmd::Sim {
            action: SimAction::Launch { app, front, .. },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert_eq!(app, "com.example.app");
        assert_eq!(front.as_deref(), Some("com.apple.Preferences"));
    }

    // `--child-env KEY=VAL` repeatable flag on `sim launch` composes
    // `SIMCTL_CHILD_*` envp at dispatch time.
    #[test]
    fn sim_launch_parses_repeated_child_env_flags() {
        let cli = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
            "--child-env",
            "SMIX_PERF_RECEIVER_URL=http://127.0.0.1:9999",
            "--child-env",
            "LAUNCH_FORCE_PUSH=true",
        ])
        .expect("parse sim launch with --child-env x2");
        let Cmd::Sim {
            action:
                SimAction::Launch {
                    device,
                    app,
                    front,
                    child_env,
                    launch_args,
                },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert_eq!(device, "02");
        assert_eq!(app, "com.example.app");
        assert_eq!(front, None);
        assert_eq!(
            child_env,
            vec![
                (
                    "SMIX_PERF_RECEIVER_URL".to_string(),
                    Unsaid("http://127.0.0.1:9999".to_string()),
                ),
                ("LAUNCH_FORCE_PUSH".to_string(), Unsaid("true".to_string())),
            ]
        );
        assert!(launch_args.is_empty());
    }

    // Trailing launch arguments after `--` go to simctl as
    // `xcrun simctl launch ... -- <args>`; ProcessInfo.arguments reads
    // them. Mirrors maestro yaml launchApp.arguments.
    #[test]
    fn sim_launch_parses_trailing_launch_args_after_double_dash() {
        let cli = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
            "--child-env",
            "K=V",
            "--",
            "-uitestV2Root",
            "YES",
        ])
        .expect("parse trailing args");
        let Cmd::Sim {
            action:
                SimAction::Launch {
                    launch_args,
                    child_env,
                    ..
                },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert_eq!(launch_args, vec!["-uitestV2Root", "YES"]);
        assert_eq!(child_env.len(), 1);
    }

    #[test]
    fn sim_launch_without_child_env_yields_empty_vec() {
        let cli = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
        ])
        .expect("parse bare launch");
        let Cmd::Sim {
            action: SimAction::Launch { child_env, .. },
        } = cli.cmd
        else {
            panic!("expected sim launch");
        };
        assert!(child_env.is_empty());
    }

    #[test]
    fn a_bare_key_naming_an_unset_variable_is_refused() {
        let err = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
            "--child-env",
            "SMIX_TEST_NEVER_SET_ANYWHERE",
        ])
        .expect_err("an unset variable has no value to take");
        let msg = format!("{err}");
        assert!(msg.contains("is not set"), "got: {msg}");
    }

    #[test]
    fn sim_launch_rejects_child_env_with_empty_key() {
        let err = parsed::cli([
            "smix",
            "sim",
            "launch",
            "--device",
            "02",
            "--app",
            "com.example.app",
            "--child-env",
            "=just_value",
        ])
        .expect_err("must reject empty KEY");
        let msg = format!("{err}");
        assert!(msg.contains("empty KEY"), "msg: {msg}");
    }

    #[test]
    fn every_device_subcommand_accepts_alias_ref() {
        // Parse-level guarantee that the surface is alias-first: no
        // subcommand should reject a non-UDID device string at parse time.
        for line in [
            "sim boot --device 02",
            "sim shutdown --device ios-17",
            "sim erase --device 02",
            "sim screenshot --device 02 /tmp/x.png",
            "sim launch --device 02 --app com.example.app",
            "sim terminate --device 02 --app com.example.app",
            "sim install --device 02 /tmp/App.app",
            "sim uninstall --device 02 --app com.example.app",
            "sim clear-data --device 02 --app com.example.app",
            "sim openurl --device 02 https://example.com",
            "sim navigation --device emulator-6554",
            "sim keyboard --device 02 tab shift+tab space",
            "sim navigation --device emulator-6554 three-button",
            "sim keychain-reset --device 02",
            "sim permission --device 02 --app a.b notifications allow",
            "sim push --device 02 --app a.b --payload -",
            "sim lock --device 02",
            "sim notification list --device 02 --app a.b",
            "sim notification tap --device 02 --app a.b --title T",
            "sim resolve --device 02",
            "runner up --device 02",
            "runner down --device 02",
            "capsule up --device 02 --app a.b",
            "record start --device 02 --output /tmp/x.mp4",
        ] {
            let argv: Vec<&str> = std::iter::once("smix").chain(line.split(' ')).collect();
            parsed::cli(&argv).unwrap_or_else(|e| panic!("{argv:?} failed to parse: {e}"));
        }
    }

    /// `--app` means the same on both platforms: the app `runner up`
    /// leaves in front.
    #[test]
    fn android_runner_up_takes_the_app_under_test() {
        let cli = parsed::cli([
            "smix",
            "runner",
            "up",
            "--device",
            "emulator-6554",
            "--platform",
            "android",
            "--app",
            "dev.smix.fixture",
            "--no-launch",
        ])
        .expect("--app and --no-launch parse for Android runner up");
        let Cmd::Runner {
            action: RunnerAction::Up { app, no_launch, .. },
        } = cli.cmd
        else {
            panic!("parsed as something other than runner up");
        };
        assert_eq!(app.as_deref(), Some("dev.smix.fixture"));
        assert!(no_launch);
    }

    /// The command tree is one clap can actually build.
    ///
    /// clap checks a long list of internal contradictions only when a
    /// command is built, which happens on the first real invocation —
    /// so a malformed argument is not a compile error and not a failing
    /// unit test, it is a panic in front of whoever ran `smix` next. A
    /// `bool` positional shipped exactly that way during 10.2: clap
    /// gives `bool` the flag treatment, a positional flag takes no
    /// value, and *every* subcommand panicked, not just the new one.
    ///
    /// `debug_assert()` is clap's own name for these checks. It costs a
    /// millisecond and covers every argument anyone adds after this.
    #[test]
    fn the_command_tree_is_one_clap_can_build() {
        use clap::CommandFactory;
        crate::outcome::with_json_everywhere(Cli::command()).debug_assert();
    }

    /// `--animations` exists on `smix run` and is off by default.
    ///
    /// The default is the whole change: a run quietens the device
    /// unless this is passed. Read off the clap tree rather than the
    /// help text, because the text is generated from the tree and
    /// checking it would be checking the rendering.
    #[test]
    fn the_animations_flag_is_off_by_default() {
        use clap::CommandFactory;
        let cli = Cli::command();
        let run = cli
            .get_subcommands()
            .find(|c| c.get_name() == "run")
            .expect("`smix run` still exists");
        let arg = run
            .get_arguments()
            .find(|a| a.get_id() == "animations")
            .expect("`smix run --animations` exists");
        assert_eq!(
            arg.get_default_values(),
            ["false"],
            "the flag stopped defaulting to false, so a run no longer \
             quietens the device unless asked"
        );
    }
}
