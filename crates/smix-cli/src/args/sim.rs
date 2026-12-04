use crate::DeviceKindArg;
use crate::accessibility_cmd;
use crate::app_data_cmd;
use crate::appearance_cmd;
use crate::budget_cmd;
use crate::keyboard_cmd;
use crate::locale_cmd;
use crate::lock_cmd;
use crate::navigation_cmd;
use crate::notification_cmd;
use crate::orientation_cmd;
use crate::parse_kv_pair;
use crate::parse_on_off;
use crate::permission_cmd;
use crate::push_cmd;
use crate::settings_cmd;
use crate::sim_create;
use crate::sim_log;
use crate::sim_split;
use crate::terminate_cmd;
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub(crate) enum SimAction {
    /// List the simulators simctl knows and the Android devices adb lists.
    List {
        /// Output as JSON instead of human-readable table.
        #[arg(long)]
        json: bool,
        /// List the devices smix has recorded, with their aliases,
        /// instead of the ones the platform reports.
        ///
        /// These are two different questions and nothing answered the
        /// second one. `smix sim list` asks simctl and adb, so it
        /// returns the same thing from every checkout whether or not
        /// device records are shared — which made it useless as
        /// evidence that they are.
        #[arg(long)]
        registered: bool,
    },
    /// Print the identifier a device ref resolves to, and which book said so.
    ///
    /// The identifier goes to stdout, alone, so `$(smix sim resolve x)`
    /// keeps working. Which registry answered goes to stderr: this
    /// machine's, a checkout's legacy `.smix/sims.json`, or the one
    /// `SMIX_SIMS_JSON` names. When this machine's registry and a
    /// checkout's book give the alias to two different devices, nothing
    /// is printed to stdout and the command fails naming both.
    ///
    /// A harness driving smix from outside should read this — with
    /// `--json` — rather than any registry file: `.smix/sims.json` is a
    /// legacy book smix reads and never writes.
    Resolve {
        /// The alias to look up.
        device: String,
        /// One JSON object: `ref`, `id`, `alias`, `source` (`kind` and
        /// `path`), `deviceKind`, and for an emulator its `avd`.
        #[arg(long)]
        json: bool,
    },
    /// Record a device under an alias, creating the registry when
    /// absent. This is the bootstrap: alias-form device refs fail on a
    /// fresh checkout until a registry exists, and a physical device
    /// cannot be addressed at all until it is registered.
    ///
    /// A virtual device is checked against the catalogue its own
    /// platform keeps — `--kind simulator` (the default) against
    /// `simctl`, `--kind emulator` against `adb` — and its name and
    /// runtime are read from there, so only the UDID and alias are
    /// needed. A physical device is taken as given: nothing here can
    /// enumerate the world's phones, which is why registering one is a
    /// deliberate act rather than a lookup.
    Register {
        /// The short name this device answers to from now on.
        alias: String,
        /// The device's own identifier: a CoreSimulator UDID, an
        /// `emulator-<port>` serial, or a phone's UDID.
        #[arg(long)]
        udid: String,
        /// BCP 47 locale to enforce at boot (e.g. `ja-JP`). Optional.
        #[arg(long)]
        locale: Option<String>,
        /// Dedicated runner port for this sim. Optional.
        #[arg(long = "runner-port")]
        runner_port: Option<u16>,
        /// What kind of device this is.
        ///
        /// Defaults to a simulator, which is the case that must keep
        /// working without anyone learning a new flag. A physical value
        /// changes two things: the identifier is taken as given rather
        /// than looked up in simctl (which lists no phones), and
        /// destructive actions are refused on it until
        /// `smix sim allow-destructive` is run once.
        #[arg(long, value_enum, default_value_t = DeviceKindArg::Simulator)]
        kind: DeviceKindArg,
        /// Human-readable name for a physical device. Ignored for
        /// simulators, whose name comes from simctl.
        #[arg(long)]
        name: Option<String>,
        /// An emulator's AVD, by name: registers it while it is off, and
        /// `smix sim boot` starts that AVD on the serial's port.
        #[arg(long)]
        avd: Option<String>,
    },
    /// Boot a simulator or Android emulator.
    Boot {
        /// Which device to boot, by UDID or registry alias.
        device: String,
        /// Boot an Android emulator from scratch instead of its Quick Boot
        /// snapshot, which keeps whatever state the device stopped in.
        #[arg(long)]
        cold: bool,
        /// Accepted for older scripts: an Android emulator has no window
        /// unless `--window` asks for one.
        #[arg(long)]
        no_window: bool,
        /// Show the Android emulator's window on the desktop.
        #[arg(long, conflicts_with = "no_window")]
        window: bool,
        /// Wait up to this many seconds for room when the machine has none.
        #[arg(long, default_value_t = 0)]
        wait: u64,
        /// An Android emulator's lock-screen PIN (or a password of letters
        /// and digits), entered with no window once it is up so that apps
        /// can start. `SMIX_UNLOCK_PIN` is the default. Never written down.
        #[arg(long)]
        unlock_pin: Option<String>,
    },
    /// Shut down a simulator or Android emulator.
    Shutdown {
        /// Which device to shut down, by UDID or registry alias.
        device: String,
    },
    /// Erase a simulator's data.
    Erase {
        /// Which device to wipe, by UDID or registry alias.
        device: String,
    },
    /// How much room this machine has for devices; `--need` checks it
    /// against the devices about to be booted.
    Budget(budget_cmd::BudgetArgs),
    /// Rebuild a simulator's PosterBoard store when PosterBoard cannot
    /// load it (it then crashes at every start). Booting through smix
    /// already does this for a simulator that is off; a running one is shut
    /// down first, which is refused unless smix booted it and nobody holds
    /// it. Only the wallpaper and clock face are lost.
    Repair {
        /// Which simulator, by UDID or registry alias.
        device: String,
    },
    /// Fold or unfold a foldable simulator (iPhone Duo): `closed`,
    /// `half-open` or `open`. Returns once the panel the posture lights is
    /// the lit one. Nothing appears on screen and no permission is needed:
    /// the hinge angle goes to the simulator the way Device Hub's own hinge
    /// control sends it.
    Posture {
        /// Which simulator to fold, by UDID or registry alias.
        device: String,
        /// `closed`, `half-open` or `open`.
        posture: smix_simctl::posture::Posture,
    },
    /// Take a screenshot (PNG). Pass `-` to write raw PNG to stdout.
    Screenshot {
        /// Which device to photograph, by UDID or registry alias.
        device: String,
        /// Where to write the PNG.
        out: PathBuf,
        /// The runner that photographs a phone `devicectl` cannot, by its port.
        #[arg(long = "runner-port", env = "SMIX_RUNNER_PORT")]
        runner_port: Option<u16>,
    },
    /// Launch an app by bundle id; prints the pid. Accepts repeatable
    /// `--child-env KEY=VAL` flags to inject `SIMCTL_CHILD_KEY=VAL` envp
    /// onto the simctl process — the launched app reads it back via
    /// `ProcessInfo().environment["KEY"]`. Used to prelaunch an app
    /// before any `openLink` so iOS treats the URL as in-app routing
    /// (sidesteps the SpringBoard "Open in '`<App>`'?" dialog).
    Launch {
        /// Which device, by UDID or registry alias.
        device: String,
        /// The app to launch.
        bundle_id: String,
        /// `--child-env KEY=VAL` (repeatable). KEY is the bare name the
        /// app reads; the `SIMCTL_CHILD_` prefix is added automatically.
        /// Already-prefixed keys pass through unchanged.
        #[arg(long = "child-env", value_parser = parse_kv_pair, action = clap::ArgAction::Append)]
        child_env: Vec<(String, String)>,
        /// Process-level launch arguments forwarded after a `--`
        /// separator to `xcrun simctl launch ... -- <args>`. Mirrors
        /// maestro yaml `launchApp.arguments`. Conventionally an
        /// alternating `-key value` shape, but treated as opaque argv.
        #[arg(last = true)]
        launch_args: Vec<String>,
    },
    /// Terminate an app by bundle id.
    Terminate(terminate_cmd::TerminateArgs),
    /// Put an app on a device: an `.app` on a simulator, an `.apk` on an
    /// Android emulator or phone.
    ///
    /// A simulator goes through `simctl`, an emulator or an Android
    /// phone through `adb`. A physical iPhone has no path here and is
    /// refused rather than attempted — installing on one needs
    /// `devicectl` and a provisioning profile, which nothing in smix
    /// wires up.
    ///
    /// adb's own failures are passed through as it reports them: an
    /// `.apk` signed by a different key does not replace the installed
    /// one, and you get adb's words for why rather than smix's guess.
    Install {
        /// Which device, by UDID or registry alias.
        device: String,
        /// Path to the `.app` bundle or `.apk` to install.
        app_path: PathBuf,
    },
    /// Take an app off a device, by bundle id on Apple platforms and by
    /// package name on Android.
    ///
    /// Reaches every kind of device smix can address. On a physical one
    /// it is refused until that device has been opted in with `smix sim
    /// allow-destructive <device>` — taking an app off somebody's phone
    /// removes its data with it.
    Uninstall {
        /// Which device, by UDID or registry alias.
        device: String,
        /// The app to remove.
        bundle_id: String,
    },
    ClearData(app_data_cmd::ClearDataArgs),
    /// Let an Android device reach a service running on this machine.
    ///
    /// The app under test dials `127.0.0.1:<port>` on the device and
    /// lands on `127.0.0.1:<port>` here — `--to` sends it to a
    /// different port on this side. A consumer's suite starts its API
    /// stub on the host; without this, a phone on the cable has no way
    /// to reach it at all, and an emulator has only a special address
    /// to remember.
    ///
    /// What is opened stays open: it survives this command, the runner,
    /// and the flow. It goes when `--remove` names it, when the device
    /// goes away, or when a teardown closes the ledger row this writes.
    ///
    /// Android only: a simulator shares this machine's loopback, an iPhone
    /// has no such channel, and both say so.
    Reverse {
        /// Which device, by serial or registry alias.
        device: String,
        /// The port the app dials on the device. It also names the
        /// route later, for `--remove`.
        port: u16,
        /// The port on this machine to land on. Defaults to the same
        /// number the device dials.
        #[arg(long, conflicts_with = "remove")]
        to: Option<u16>,
        /// Close the route this port names instead of opening one.
        #[arg(long)]
        remove: bool,
    },
    /// Turn the device's screen on.
    ///
    /// Lights the screen and waits until the power manager agrees it is
    /// on. It does **not** unlock: a device with a passcode keeps its
    /// keyguard, and the name says only what it does.
    ///
    /// Android only — a simulator's screen never sleeps, and devicectl
    /// can read a phone's lock state but not change it.
    Wake {
        /// Which device, by serial or registry alias.
        device: String,
    },
    /// Keep the screen on while the device is charging, or stop.
    ///
    /// A device setting, so it outlives the run that set it. Reading it
    /// back is part of the command: `svc power stayon` reports nothing
    /// about whether the setting took.
    ///
    /// Android only, for the same reasons as `wake`.
    StayAwake {
        /// Which device, by serial or registry alias.
        device: String,
        /// `on` to hold the screen awake on a charger, `off` to stop.
        ///
        /// `action = Set` because clap gives a `bool` field the flag
        /// treatment by default, and a positional that takes no value
        /// is a command that cannot be built at all.
        #[arg(value_parser = parse_on_off, action = clap::ArgAction::Set)]
        state: bool,
    },
    /// Grant, revoke or reset one runtime permission for an app.
    ///
    /// `simctl privacy` on a simulator (and SpringBoard's record for
    /// `notifications`), `pm grant` / `pm revoke` on Android. A physical iPhone refuses: those grants are the owner's,
    /// and devicectl has no equivalent.
    Permission(permission_cmd::PermissionArgs),
    /// Hand an app a whole push payload: APNs on a simulator, FCM on an emulator.
    ///
    /// Exits 4 when the app is not installed, 5 when it may not show
    /// notifications, 6 when the payload is not one the platform takes.
    Push(push_cmd::PushArgs),
    /// Turn the screen off, which locks it when the device has a lock screen.
    Lock(lock_cmd::LockArgs),
    /// List an app's notifications, or open one.
    Notification(notification_cmd::NotificationArgs),
    /// Print which app is in front.
    ///
    /// A read, not a command: it reports the app the device has resumed
    /// and changes nothing. Nothing resumed — a lock screen, a device
    /// still booting — prints that and exits 0.
    ///
    /// Android only: neither simctl nor devicectl reports this, and the
    /// runner answers it for an Apple device (`smix tree` names the app
    /// it read).
    Frontmost {
        /// Which device, by serial or registry alias.
        device: String,
        /// Print JSON instead of a line of prose.
        #[arg(long)]
        json: bool,
    },
    /// Print the crashes the device has recorded.
    ///
    /// Exits 0 whether or not it finds any: a read that found nothing
    /// is not a failure, and exiting non-zero would kill a healthy run
    /// under `set -e`.
    ///
    /// An Android device's crash buffer, or the reports macOS wrote for a
    /// simulator's processes — the system's as well as the app's, so a
    /// system process crashing in a loop shows. A phone's stay on the
    /// phone.
    Crashes {
        /// Which device, by serial, UDID or registry alias.
        device: String,
        /// Only reports naming this process.
        #[arg(long)]
        app: Option<String>,
        /// Print JSON instead of prose.
        #[arg(long)]
        json: bool,
    },
    /// Open a URL on a simulator, emulator or registered device.
    Openurl {
        /// Which device, by UDID or registry alias.
        device: String,
        /// The URL to open — a deeplink the app registered, or any scheme the OS handles.
        url: String,
    },
    /// Turn the device: portrait, landscape, landscapeLeft, landscapeRight or portraitUpsideDown (its runner must be up).
    Orientation(orientation_cmd::OrientationArgs),
    /// Set light or dark appearance (an emulator: its system night mode).
    Appearance(appearance_cmd::AppearanceArgs),
    /// Read, or change and read back, the accessibility settings apps on a simulator or emulator see: screen reader, switch control, reduce motion, reduce transparency, bold text, increase contrast, text size
    Accessibility(accessibility_cmd::AccessibilityArgs),
    /// Read every user setting a test may vary (accessibility, animations, display size, appearance, language, region, hour cycle, time zone, layout direction), or change some as name=value and read them all back; `--list` names them, `--default` sets what every boot here applies
    Settings(settings_cmd::SettingsArgs),
    /// Switch an emulator between three-button and gesture navigation, or print which is in use.
    Navigation(navigation_cmd::NavigationArgs),
    /// Make a new iOS simulator (`--ios`) or Android AVD from an installed system image (`--android`).
    Create(sim_create::CreateArgs),
    /// Delete a simulator or AVD that `smix sim create` made; refused while it is running or held.
    Delete {
        /// The simulator's UDID, the AVD's name, or a registry alias for either.
        device: String,
    },
    /// Print an emulator's log (logcat), narrowed by app, time, text and priority, once or followed for a set time.
    Log(sim_log::LogArgs),
    /// Put two apps side by side on an emulator at a chosen share of the screen, or end the split (`--exit`).
    Split(sim_split::SplitArgs),
    /// Allow destructive actions on a physical device, once.
    ///
    /// Simulators are never gated — they can be erased and rebuilt in a
    /// minute. A phone cannot, so wiping app data, resetting a keychain
    /// or uninstalling on one is refused until this is run. Recorded in
    /// the registry rather than confirmed per command: a confirmation
    /// that has to be typed every time ends up pasted into a script.
    AllowDestructive {
        /// Which device this consent is recorded for, by UDID or registry alias.
        device: String,
    },
    /// Forget one alias.
    ///
    /// Removes the name, not the device — another alias for the same
    /// device keeps working. The other half of `register`, which
    /// without it could only ever add.
    Unregister {
        /// The alias to forget.
        alias: String,
    },
    /// Fold per-checkout device registries into this machine's.
    ///
    /// Device records used to live in whichever `.smix/` was above the
    /// working directory, so a machine with four checkouts had four
    /// answers about the same simulators. This copies them into one
    /// place. It adds and never removes: the source registries are left
    /// exactly where they are, and running it twice does nothing the
    /// second time.
    Migrate {
        /// A checkout (or its `.smix`) to read. Repeatable. Defaults to
        /// the one above the working directory.
        ///
        /// There is no index of checkouts on a machine, so the ones
        /// that are not underfoot have to be named. Better than guessing
        /// at a list and quietly missing the tree somebody actually
        /// cares about.
        #[arg(long = "from", value_name = "DIR")]
        from: Vec<PathBuf>,
        /// Say what would move and move nothing.
        #[arg(long)]
        dry_run: bool,
    },
    KeychainReset {
        /// Which device, by UDID or registry alias.
        device: String,
    },
    /// Set the sim's locale (`AppleLanguages` + `AppleLocale`
    /// NSGlobalDomain). By default writes the values but
    /// does NOT reboot; running apps cache locale at process-start so
    /// they'll continue in the old locale until relaunched. Pass
    /// `--reboot` to have smix shut the sim down and boot it back up
    /// so the next app launch picks up the new locale cleanly. A sim
    /// that is shut down has its preferences file written instead, and
    /// starts with the new locale.
    ///
    /// Note: a locale registered with the device (`smix sim register
    /// --locale`) is applied at the next boot (`smix runner up` / `smix
    /// sim boot`).
    Locale(locale_cmd::LocaleArgs),
    /// Press keys on a simulator's hardware keyboard, or switch Full Keyboard Access.
    Keyboard(keyboard_cmd::KeyboardArgs),
    /// Passthrough for simctl subcommands smix has not wrapped yet:
    /// `smix sim exec <DEVICE> <VERB> [ARGS...]` runs
    /// `xcrun simctl <VERB> <UDID> [ARGS...]` with simctl's original
    /// argument shape. If any arg is the literal `{udid}`, the resolved
    /// UDID substitutes there instead of being injected after the verb.
    Exec {
        /// Which device, by UDID or registry alias.
        device: String,
        /// The simctl verb to run.
        verb: String,
        /// Everything after the verb, passed through untouched.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}
