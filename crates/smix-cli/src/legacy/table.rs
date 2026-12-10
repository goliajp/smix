//! The 26 spellings smix 27 refuses, one row each, with the sentence it says.
//!
//! Data only: the tests read this file too, so it names nothing else in the crate.

/// What kind of spelling a row is, which decides how a command line is matched to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A long option the command no longer takes.
    Option,
    /// A positional argument that became `now`: an option, or the command
    /// that takes the word now.
    Positional { now: &'static str },
    /// A command that is gone; any use of it matches.
    Command,
    /// An environment variable that became `now`.
    Env { now: &'static str },
}

pub(crate) struct Row {
    /// The command path in 26, without `smix`.
    pub(crate) path: &'static str,
    /// The old option, positional or variable, as 26 named it.
    pub(crate) old: &'static str,
    pub(crate) kind: Kind,
    /// A 26 command line (without `smix`) that this row, and no earlier row, answers.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "read by the tests, which run every row's line")
    )]
    pub(crate) sample: &'static str,
    pub(crate) sentence: &'static str,
}

macro_rules! legacy_rows {
    (@kind opt) => { Kind::Option };
    (@kind cmd) => { Kind::Command };
    (@kind pos $now:literal) => { Kind::Positional { now: $now } };
    (@kind env $now:literal) => { Kind::Env { now: $now } };
    ($name:ident: $($k:ident $path:literal $old:literal $(=> $now:literal)? | $sample:literal | $sentence:literal;)*) => {
        pub(crate) static $name: &[Row] = &[$(Row {
            path: $path,
            old: $old,
            kind: legacy_rows!(@kind $k $($now)?),
            sample: $sample,
            sentence: $sentence,
        }),*];
    };
}

// rows of one command are tried in this order, and the first that matches answers
legacy_rows! { ROWS:
    opt "session state" "--port" | "session state --port 1" | "error: smix session state --port is gone in smix 27; use smix status --device <DEVICE>, status finds the runner by its device";
    opt "session state" "--device" | "session state --device legacy-device" | "error: smix session state --device is gone in smix 27; use smix status --device, smix session state merged into smix status";
    opt "init" "--alias" | "init --alias legacy-alias" | "error: smix init --alias <A> is gone in smix 27; use smix sim register <A> --device <UDID>, sim register is the bootstrap";
    opt "init" "--device" | "init --device legacy-device" | "error: smix init --device is gone in smix 27; use smix sim register --device, smix init merged into smix sim register";
    opt "init" "--app" | "init --app /nonexistent/Legacy.app" | "error: smix init --app <PATH> is gone in smix 27; use smix sim install --device <DEVICE> <PATH>, installing is sim install's job";
    pos "sim resolve" "DEVICE" => "--device" | "sim resolve legacy-device" | "error: the positional device of smix sim resolve (smix sim resolve <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim register" "--udid" | "sim register --udid 00000000-0000-0000-0000-000000000000 legacy-alias" | "error: smix sim register --udid is gone in smix 27; use --device, the one way every command names a device";
    opt "sim boot" "--no-window" | "sim boot --no-window legacy-device" | "error: smix sim boot --no-window is gone in smix 27; use nothing (an emulator has no window unless --window asks), it already did nothing";
    opt "sim boot" "--wait" | "sim boot --wait 1 legacy-device" | "error: --wait on smix sim boot is gone in smix 27; use --wait-ms, every duration says its unit, and the unit is milliseconds";
    pos "sim boot" "DEVICE" => "--device" | "sim boot legacy-device" | "error: the positional device of smix sim boot (smix sim boot <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim shutdown" "DEVICE" => "--device" | "sim shutdown legacy-device" | "error: the positional device of smix sim shutdown (smix sim shutdown <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim erase" "DEVICE" => "--device" | "sim erase legacy-device" | "error: the positional device of smix sim erase (smix sim erase <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim budget" "--for" | "sim budget --for legacy-device" | "error: smix sim budget --for is gone in smix 27; use --device, the one way every command names a device";
    opt "sim budget" "--wait" | "sim budget --wait 1" | "error: --wait on smix sim budget is gone in smix 27; use --wait-ms, every duration says its unit, and the unit is milliseconds";
    pos "sim repair" "DEVICE" => "--device" | "sim repair legacy-device" | "error: the positional device of smix sim repair (smix sim repair <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim posture" "DEVICE" => "--device" | "sim posture legacy-device open" | "error: the positional device of smix sim posture (smix sim posture <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim screenshot" "DEVICE" => "--device" | "sim screenshot legacy-device /nonexistent/legacy.png" | "error: the positional device of smix sim screenshot (smix sim screenshot <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim launch" "DEVICE" => "--device" | "sim launch legacy-device com.example.legacy" | "error: the positional device of smix sim launch (smix sim launch <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim launch" "BUNDLE_ID" => "--app" | "sim launch --device legacy-device com.example.legacy" | "error: the positional app of smix sim launch (<BUNDLE_ID>) is gone in smix 27; use --app <APP>, the one name every command uses for the app under test";
    pos "sim terminate" "DEVICE" => "--device" | "sim terminate legacy-device com.example.legacy" | "error: the positional device of smix sim terminate (smix sim terminate <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim terminate" "BUNDLE_ID" => "--app" | "sim terminate --device legacy-device com.example.legacy" | "error: the positional app of smix sim terminate (<BUNDLE_ID>) is gone in smix 27; use --app <APP>, the one name every command uses for the app under test";
    pos "sim install" "DEVICE" => "--device" | "sim install legacy-device /nonexistent/Legacy.app" | "error: the positional device of smix sim install (smix sim install <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim uninstall" "DEVICE" => "--device" | "sim uninstall legacy-device com.example.legacy" | "error: the positional device of smix sim uninstall (smix sim uninstall <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim uninstall" "BUNDLE_ID" => "--app" | "sim uninstall --device legacy-device com.example.legacy" | "error: the positional app of smix sim uninstall (<BUNDLE_ID>) is gone in smix 27; use --app <APP>, the one name every command uses for the app under test";
    pos "sim clear-data" "DEVICE" => "--device" | "sim clear-data legacy-device com.example.legacy" | "error: the positional device of smix sim clear-data (smix sim clear-data <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim clear-data" "BUNDLE_ID" => "--app" | "sim clear-data --device legacy-device com.example.legacy" | "error: the positional app of smix sim clear-data (<BUNDLE_ID>) is gone in smix 27; use --app <APP>, the one name every command uses for the app under test";
    pos "sim reverse" "DEVICE" => "--device" | "sim reverse legacy-device 8080" | "error: the positional device of smix sim reverse (smix sim reverse <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim wake" "DEVICE" => "--device" | "sim wake legacy-device" | "error: the positional device of smix sim wake (smix sim wake <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim stay-awake" "DEVICE" => "--device" | "sim stay-awake legacy-device on" | "error: the positional device of smix sim stay-awake (smix sim stay-awake <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim permission" "DEVICE" => "--device" | "sim permission legacy-device com.example.legacy notifications allow" | "error: the positional device of smix sim permission (smix sim permission <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim permission" "BUNDLE_ID" => "--app" | "sim permission --device legacy-device com.example.legacy notifications allow" | "error: the positional app of smix sim permission (<BUNDLE_ID>) is gone in smix 27; use --app <APP>, the one name every command uses for the app under test";
    opt "sim push" "--bundle" | "sim push --bundle com.example.legacy legacy-device" | "error: --bundle on smix sim push is gone in smix 27; use --app, the one name every command uses for the app under test";
    pos "sim push" "DEVICE" => "--device" | "sim push legacy-device" | "error: the positional device of smix sim push (smix sim push <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim lock" "DEVICE" => "--device" | "sim lock legacy-device" | "error: the positional device of smix sim lock (smix sim lock <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim notification list" "--bundle" | "sim notification list --bundle com.example.legacy legacy-device" | "error: --bundle on smix sim notification list is gone in smix 27; use --app, the one name every command uses for the app under test";
    pos "sim notification list" "DEVICE" => "--device" | "sim notification list legacy-device" | "error: the positional device of smix sim notification list (smix sim notification list <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim notification tap" "--bundle" | "sim notification tap --bundle com.example.legacy legacy-device" | "error: --bundle on smix sim notification tap is gone in smix 27; use --app, the one name every command uses for the app under test";
    opt "sim notification tap" "--port" | "sim notification tap --port 1 legacy-device" | "error: --port on smix sim notification tap is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    pos "sim notification tap" "DEVICE" => "--device" | "sim notification tap legacy-device" | "error: the positional device of smix sim notification tap (smix sim notification tap <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim frontmost" "DEVICE" => "--device" | "sim frontmost legacy-device" | "error: the positional device of smix sim frontmost (smix sim frontmost <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim crashes" "DEVICE" => "--device" | "sim crashes legacy-device" | "error: the positional device of smix sim crashes (smix sim crashes <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim openurl" "DEVICE" => "--device" | "sim openurl legacy-device https://example.com" | "error: the positional device of smix sim openurl (smix sim openurl <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim orientation" "--port" | "sim orientation --port 1 legacy-device portrait" | "error: --port on smix sim orientation is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    pos "sim orientation" "DEVICE" => "--device" | "sim orientation legacy-device portrait" | "error: the positional device of smix sim orientation (smix sim orientation <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim appearance" "DEVICE" => "--device" | "sim appearance legacy-device dark" | "error: the positional device of smix sim appearance (smix sim appearance <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim appearance" "MODE" => "sim settings" | "sim appearance --device legacy-device dark" | "error: smix sim appearance <MODE> is gone in smix 27; use smix sim settings appearance=<MODE>, smix sim appearance merged into smix sim settings";
    pos "sim accessibility" "DEVICE" => "--device" | "sim accessibility legacy-device" | "error: the positional device of smix sim accessibility (smix sim accessibility <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim settings" "DEVICE" => "--device" | "sim settings legacy-device appearance=dark" | "error: the positional device of smix sim settings (smix sim settings <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim navigation" "DEVICE" => "--device" | "sim navigation legacy-device" | "error: the positional device of smix sim navigation (smix sim navigation <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim create" "--device" | "sim create --device Pixel-7" | "error: smix sim create --device is gone in smix 27; use --profile, --device names an existing device on every other command";
    pos "sim delete" "DEVICE" => "--device" | "sim delete legacy-device" | "error: the positional device of smix sim delete (smix sim delete <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim log" "--timeout" | "sim log --timeout 1 legacy-device" | "error: --timeout on smix sim log is gone in smix 27; use --timeout-ms, every duration says its unit, and the unit is milliseconds";
    pos "sim log" "DEVICE" => "--device" | "sim log legacy-device" | "error: the positional device of smix sim log (smix sim log <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim split" "DEVICE" => "--device" | "sim split legacy-device" | "error: the positional device of smix sim split (smix sim split <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim allow-destructive" "DEVICE" => "--device" | "sim allow-destructive legacy-device" | "error: the positional device of smix sim allow-destructive (smix sim allow-destructive <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "sim migrate" "--from" | "sim migrate --from /nonexistent/checkout" | "error: smix sim migrate --from is gone in smix 27; use smix lease migrate --from, smix sim migrate merged into smix lease migrate";
    opt "sim migrate" "--dry-run" | "sim migrate --dry-run" | "error: smix sim migrate --dry-run is gone in smix 27; use smix lease migrate --dry-run, smix sim migrate merged into smix lease migrate";
    pos "sim keychain-reset" "DEVICE" => "--device" | "sim keychain-reset legacy-device" | "error: the positional device of smix sim keychain-reset (smix sim keychain-reset <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim locale" "DEVICE" => "--device" | "sim locale legacy-device ja-JP" | "error: the positional device of smix sim locale (smix sim locale <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim keyboard" "DEVICE" => "--device" | "sim keyboard legacy-device tab" | "error: the positional device of smix sim keyboard (smix sim keyboard <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "sim exec" "DEVICE" => "--device" | "sim exec legacy-device status_bar" | "error: the positional device of smix sim exec (smix sim exec <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "runner up" "--bundle" | "runner up --bundle com.example.legacy legacy-device" | "error: --bundle on smix runner up is gone in smix 27; use --app, the one name every command uses for the app under test";
    pos "runner up" "DEVICE" => "--device" | "runner up legacy-device" | "error: the positional device of smix runner up (smix runner up <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "runner down" "DEVICE" => "--device" | "runner down legacy-device" | "error: the positional device of smix runner down (smix runner down <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "runner forward" "--port" | "runner forward --port 1 legacy-device" | "error: smix runner forward --port is gone in smix 27; use --device-port, --port alone named the runner's port on every other command";
    pos "runner forward" "DEVICE" => "--device" | "runner forward legacy-device" | "error: the positional device of smix runner forward (smix runner forward <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "runner list-sessions" "--runner-port" | "runner list-sessions --runner-port 1" | "error: smix runner list-sessions --runner-port is gone in smix 27; use smix status --device <DEVICE>, status finds the runner by its device";
    opt "runner list" "--prune" | "runner list --prune" | "error: smix runner list --prune is gone in smix 27; use smix lease prune, deleting dead rows is the ledger's job";
    pos "lease owner" "DEVICE" => "--device" | "lease owner legacy-device" | "error: smix lease owner <DEVICE> is gone in smix 27; use smix status --device <DEVICE>, smix lease owner merged into smix status";
    pos "lease status" "DEVICE" => "--device" | "lease status legacy-device" | "error: the positional device of smix lease status (smix lease status <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "lease reconcile" "DEVICE" => "--device" | "lease reconcile legacy-device" | "error: the positional device of smix lease reconcile (smix lease reconcile <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "lease claim" "DEVICE" => "--device" | "lease claim legacy-device" | "error: the positional device of smix lease claim (smix lease claim <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "lease release" "DEVICE" => "--device" | "lease release legacy-device" | "error: the positional device of smix lease release (smix lease release <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "lease acquire" "--max-wait" | "lease acquire --max-wait 1" | "error: --max-wait on smix lease acquire is gone in smix 27; use --max-wait-ms, every duration says its unit, and the unit is milliseconds";
    opt "lease acquire" "--idle" | "lease acquire --idle 1" | "error: --idle on smix lease acquire is gone in smix 27; use --idle-ms, every duration says its unit, and the unit is milliseconds";
    pos "record start" "DEVICE" => "--device" | "record start legacy-device" | "error: the positional device of smix record start (smix record start <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "record stop" "DEVICE" => "--device" | "record stop legacy-device" | "error: the positional device of smix record stop (smix record stop <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "record status" "DEVICE" => "--device" | "record status legacy-device" | "error: the positional device of smix record status (smix record status <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "capsule up" "--bundle" | "capsule up --bundle com.example.legacy legacy-device" | "error: --bundle on smix capsule up is gone in smix 27; use --app, the one name every command uses for the app under test";
    pos "capsule up" "DEVICE" => "--device" | "capsule up legacy-device" | "error: the positional device of smix capsule up (smix capsule up <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    pos "capsule down" "DEVICE" => "--device" | "capsule down legacy-device" | "error: the positional device of smix capsule down (smix capsule down <DEVICE>) is gone in smix 27; use --device <DEVICE>, the one way every command names a device";
    opt "tap" "--port" | "tap --port 1 id:legacy" | "error: --port on smix tap is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "find" "--port" | "find --port 1 id:legacy" | "error: --port on smix find is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "wait-for" "--timeout" | "wait-for --timeout 1 id:legacy" | "error: --timeout on smix wait-for is gone in smix 27; use --timeout-ms, every duration says its unit, and the unit is milliseconds";
    opt "wait-for" "--port" | "wait-for --port 1 id:legacy" | "error: --port on smix wait-for is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "fill" "--port" | "fill --port 1 id:legacy" | "error: --port on smix fill is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "press-key" "--port" | "press-key --port 1 return" | "error: --port on smix press-key is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "swipe" "--port" | "swipe --port 1 down" | "error: --port on smix swipe is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    pos "swipe" "DIRECTION" => "--direction" | "swipe down" | "error: smix swipe <DIRECTION> is gone in smix 27; use --direction with the opposite word (26 `swipe down` is 27 `swipe --direction up`): the direction is the way the finger moves now";
    opt "pinch" "--port" | "pinch --port 1 id:legacy" | "error: --port on smix pinch is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "rotate-crown" "--port" | "rotate-crown --port 1 1" | "error: --port on smix rotate-crown is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "long-press" "--port" | "long-press --port 1 id:legacy" | "error: --port on smix long-press is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "drag" "--port" | "drag --port 1 id:legacy point:50%,50%" | "error: --port on smix drag is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "hover" "--port" | "hover --port 1 id:legacy" | "error: --port on smix hover is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "window-size" "--port" | "window-size --port 1 800x600" | "error: --port on smix window-size is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "scroll" "--port" | "scroll --port 1 id:legacy" | "error: --port on smix scroll is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "hide-keyboard" "--port" | "hide-keyboard --port 1" | "error: --port on smix hide-keyboard is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "tree" "--port" | "tree --port 1" | "error: --port on smix tree is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "describe" "--port" | "describe --port 1" | "error: --port on smix describe is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "system-popups" "--port" | "system-popups --port 1" | "error: --port on smix system-popups is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "system-popup-action" "--port" | "system-popup-action --port 1 p b" | "error: --port on smix system-popup-action is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "run-script" "--port" | "run-script --port 1 /nonexistent/script.yaml" | "error: smix run-script --port is gone in smix 27; use a shell script of smix commands, or smix run with a flow, run-script is gone";
    opt "run-script" "--device" | "run-script --device legacy-device /nonexistent/script.yaml" | "error: smix run-script --device is gone in smix 27; use a shell script of smix commands, or smix run with a flow, run-script is gone";
    opt "run-script" "--platform" | "run-script --platform ios /nonexistent/script.yaml" | "error: smix run-script --platform is gone in smix 27; use a shell script of smix commands, or smix run with a flow, run-script is gone";
    cmd "run-script" "PATH" | "run-script /nonexistent/script.yaml" | "error: smix run-script <PATH> is gone in smix 27; use a shell script of smix commands, or smix run with a flow, run-script is gone";
    opt "run" "--bundle-id" | "run --bundle-id com.example.legacy /nonexistent/flow.yaml" | "error: --bundle-id on smix run is gone in smix 27; use --app, the one name every command uses for the app under test";
    opt "run" "--gate-signal-timeout" | "run --gate-signal-timeout 1000 /nonexistent/flow.yaml" | "error: --gate-signal-timeout on smix run is gone in smix 27; use --gate-signal-timeout-ms, every duration says its unit, and the unit is milliseconds";
    opt "authoring generate" "--app-id" | "authoring generate --app-id com.example.legacy /nonexistent/in.json" | "error: --app-id on smix authoring generate is gone in smix 27; use --app, the one name every command uses for the app under test";
    opt "authoring tap-record" "--duration" | "authoring tap-record --duration 1" | "error: --duration on smix authoring tap-record is gone in smix 27; use --duration-ms, every duration says its unit, and the unit is milliseconds";
    opt "authoring tap-record" "--port" | "authoring tap-record --port 1" | "error: --port on smix authoring tap-record is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "authoring tap-record" "--app-id" | "authoring tap-record --app-id com.example.legacy" | "error: --app-id on smix authoring tap-record is gone in smix 27; use --app, the one name every command uses for the app under test";
    opt "authoring suggest" "--port" | "authoring suggest --port 1 text:Leg" | "error: --port on smix authoring suggest is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "authoring capture-tree" "--port" | "authoring capture-tree --port 1 /nonexistent/out.json" | "error: --port on smix authoring capture-tree is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "authoring diff-tree" "--port" | "authoring diff-tree --port 1 /nonexistent/tree.json" | "error: --port on smix authoring diff-tree is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "authoring propose" "--bundle" | "authoring propose --bundle /nonexistent/bundle /nonexistent/flow.yaml" | "error: smix authoring propose --bundle is gone in smix 27; use --bundle-dir, --bundle named an app on every other command";
    opt "authoring record" "--duration-secs" | "authoring record --duration-secs 1 /nonexistent/out.json" | "error: --duration-secs on smix authoring record is gone in smix 27; use --duration-ms, every duration says its unit, and the unit is milliseconds";
    opt "authoring record" "--port" | "authoring record --port 1 /nonexistent/out.json" | "error: --port on smix authoring record is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    opt "authoring record" "--app-id" | "authoring record --app-id com.example.legacy /nonexistent/out.json" | "error: --app-id on smix authoring record is gone in smix 27; use --app, the one name every command uses for the app under test";
    opt "run" "--format" | "run --format json /nonexistent/flow.yaml" | "error: smix run --format json|junit is gone in smix 27; use --json, or --junit, every command prints JSON with --json";
    opt "run" "--port" | "run --port 1 /nonexistent/flow.yaml" | "error: --port on smix run is gone in smix 27; use --runner-port, the one name every command uses for the runner's port";
    env "run" "SMIX_UDID" => "SMIX_DEVICE" | "run /nonexistent/flow.yaml" | "error: SMIX_UDID is gone in smix 27; use SMIX_DEVICE, the variable is named after the flag it fills, --device";
}

// a command that is gone answers for itself when none of its old flags was typed
legacy_rows! { GONE_COMMANDS:
    cmd "init" "init" | "init" | "error: smix init is gone in smix 27; use smix sim register <ALIAS> --device <DEVICE>, smix init merged into smix sim register";
    cmd "sim migrate" "sim migrate" | "sim migrate" | "error: smix sim migrate is gone in smix 27; use smix lease migrate, smix sim migrate merged into smix lease migrate";
    cmd "authoring tap-record" "authoring tap-record" | "authoring tap-record -o /nonexistent/out.yaml" | "error: smix authoring tap-record is gone in smix 27; use smix authoring capture-taps, record only means screen recording";
    cmd "authoring record" "authoring record" | "authoring record /nonexistent/out.json" | "error: smix authoring record is gone in smix 27; use smix authoring sample-tree, record only means screen recording";
    cmd "session state" "session state" | "session state" | "error: smix session state is gone in smix 27; use smix status --device <DEVICE>, smix session state merged into smix status";
    cmd "runner list-sessions" "runner list-sessions" | "runner list-sessions" | "error: smix runner list-sessions is gone in smix 27; use smix status --device <DEVICE>, smix runner list-sessions merged into smix status";
    cmd "runner list" "runner list" | "runner list" | "error: smix runner list is gone in smix 27; use smix status, smix runner list merged into smix status";
    cmd "lease list" "lease list" | "lease list" | "error: smix lease list is gone in smix 27; use smix status, smix lease list merged into smix status";
    cmd "lease owner" "lease owner" | "lease owner --device legacy-device" | "error: smix lease owner is gone in smix 27; use smix status --device <DEVICE>, smix lease owner merged into smix status";
    cmd "sim appearance" "sim appearance" | "sim appearance --device legacy-device" | "error: smix sim appearance is gone in smix 27; use smix sim settings appearance=<light|dark>, smix sim appearance merged into smix sim settings";
}
