//! A value typed on the command line that cannot apply to this kind of
//! device is refused as the command line's fault: exit 2, before anything
//! is sent, whichever command it was typed for. These exited 1 from
//! `sim permission`, `sim boot`, `sim launch`, `sim terminate`, `sim
//! locale`, the settings commands and `runner up --platform android`
//! while `runner up --team` exited 2 for the same kind of mistake.

use super::a_device_change_is_read_back::{Host, done};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use std::collections::BTreeSet;
use std::path::Path;

const USAGE: i32 = 2;
const AVD: &str = "made-up-avd";
const EMULATOR: &str = "emulator-5998";
const ADB: &str = "devices*) printf 'List of devices attached\\nemulator-5998\\tdevice\\n'; exit 0;;\n\
                   *emu\\ avd\\ name*) echo made-up-avd; echo OK; exit 0;;";
const NOTHING_RUNNING: &str = "devices*) echo 'List of devices attached'; exit 0;;";
const SIM: &str = "made-up-sim";
const EMU: &str = "made-up-emu";
const PHONE: &str = "made-up-phone";

fn src() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// The refusals of this kind, read from where they are declared.
fn declared() -> BTreeSet<String> {
    let body = std::fs::read_to_string(src().join("not_for_this_kind.rs")).unwrap();
    let (_, after) = body
        .split_once("pub(crate) enum Typed {")
        .expect("the enum");
    let (variants, _) = after.split_once("\n}").expect("the enum ends");
    variants
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| l.trim_end_matches(',').to_string())
        .collect()
}

/// Refusals whose command answers in another shape, each driven by the
/// test file named beside it: `run` answers with one object a flow.
const DRIVEN_ELSEWHERE: [(&str, &str); 3] = [
    ("RunAppLog", "a_phone_s_app_log_is_refused_before_the_run"),
    (
        "RunLogFile",
        "a_log_file_that_is_no_regular_file_is_refused_before_the_run",
    ),
    (
        "RunMetroLogFile",
        "a_log_file_that_is_no_regular_file_is_refused_before_the_run",
    ),
];

/// A command line for each refusal, and words its sentence has.
pub(super) fn lines() -> Vec<(&'static str, Vec<&'static str>, &'static str)> {
    let on = |device: &'static str, before: &[&'static str], after: &[&'static str]| {
        [before, &["--device", device], after].concat()
    };
    vec![
        (
            "PermissionOfAnotherPlatform",
            on(
                SIM,
                &["sim", "permission"],
                &["--app", "a.b", "storage", "grant"],
            ),
            "storage is an Android permission",
        ),
        (
            "PermissionOfAnotherPlatform",
            on(
                EMU,
                &["sim", "permission"],
                &["--app", "a.b", "faceid", "grant"],
            ),
            "faceid is an iOS permission",
        ),
        (
            "PermissionASimulatorCannotBeTold",
            on(
                SIM,
                &["sim", "permission"],
                &["--app", "a.b", "bluetooth", "revoke"],
            ),
            "bluetooth cannot be set on a simulator",
        ),
        (
            "BootFlag",
            on(SIM, &["sim", "boot"], &["--cold"]),
            "has no boot snapshot to skip",
        ),
        (
            "BootFlag",
            on(SIM, &["sim", "boot"], &["--window"]),
            "is an iOS simulator, and --window shows an Android emulator's window",
        ),
        (
            "BootUnlockPin",
            on(SIM, &["sim", "boot"], &["--unlock-pin", "1357"]),
            "is not an Android emulator",
        ),
        (
            "LaunchChildEnv",
            on(
                EMU,
                &["sim", "launch"],
                &["--app", "a.b", "--child-env", "K=V"],
            ),
            "only a simulator's launchd can do that",
        ),
        (
            "TerminateReclaim",
            on(PHONE, &["sim", "terminate"], &["--app", "a.b", "--reclaim"]),
            "--reclaim is for simulators and emulators",
        ),
        (
            "TerminateSignal",
            on(
                SIM,
                &["sim", "terminate"],
                &["--app", "a.b", "--signal", "KILL"],
            ),
            "made-up-sim is an iOS Simulator; nothing was sent to it",
        ),
        (
            "TerminateSignal",
            on(
                PHONE,
                &["sim", "terminate"],
                &["--app", "a.b", "--signal", "KILL"],
            ),
            "made-up-phone is a physical Android device; nothing was sent to it",
        ),
        (
            "LocaleReboot",
            on(EMU, &["sim", "locale"], &["ja-JP", "--reboot"]),
            "--reboot is for simulators",
        ),
        (
            "SettingOfAnotherPlatform",
            on(SIM, &["sim", "settings"], &["time-zone=Asia/Tokyo"]),
            "a simulator keeps the Mac's time zone",
        ),
        (
            "SettingOfAnotherPlatform",
            on(EMU, &["sim", "settings"], &["reduce-transparency=on"]),
            "Android has no reduce-transparency setting",
        ),
        (
            "SettingValueOfAnotherPlatform",
            on(SIM, &["sim", "settings"], &["appearance=auto"]),
            "appearance: expected dark or light",
        ),
        (
            "RunnerUpIosFlag",
            on(
                "emulator-5996",
                &["runner", "up", "--platform", "android"],
                &["--supervise"],
            ),
            "iOS-only",
        ),
        (
            "RunnerUpSigning",
            on(
                SIM,
                &["runner", "up"],
                &["--app", "a.b", "--team", "ZZTEAM0001"],
            ),
            "--team ZZTEAM0001 applies to a physical iPhone only",
        ),
        (
            "RunnerPlatformOfAnotherKind",
            on(SIM, &["runner", "cycle", "--platform", "android"], &[]),
            "made-up-sim is an iOS Simulator. Leave --platform out",
        ),
        (
            "RunnerPlatformOfAnotherKind",
            on(
                PHONE,
                &["runner", "up", "--platform", "ios"],
                &["--app", "a.b"],
            ),
            "made-up-phone is a physical Android device. Leave --platform out",
        ),
        (
            "RunnerPlatformOfAnotherKind",
            on(EMU, &["runner", "down", "--platform", "ios"], &[]),
            "made-up-emu is an Android emulator. Leave --platform out",
        ),
        (
            "RunnerPlatformOfAnotherKind",
            on(SIM, &["runner", "uninstall", "--platform", "android"], &[]),
            "made-up-sim is an iOS Simulator. Leave --platform out",
        ),
        (
            "RunnerProjectOfAndroid",
            on(
                PHONE,
                &["runner", "cycle"],
                &["--runner-project", "/made-up/SmixRunner.xcodeproj"],
            ),
            "does not take --runner-project",
        ),
        (
            "RunnerAndroidNeedsDevice",
            vec!["runner", "cycle", "--platform", "android"],
            "add --device <serial>",
        ),
        (
            "RunnerInstallAndroidPath",
            vec!["runner", "install", "--platform", "android", "--path", "x"],
            "leave --path out",
        ),
        (
            "RegisterValue",
            on(
                SIMULATOR,
                &["sim", "register", "another"],
                &[
                    "--kind",
                    "simulator",
                    "--runner-bundle-prefix",
                    "com.example",
                ],
            ),
            "--runner-bundle-prefix",
        ),
        (
            "RegisterValue",
            on(
                SIMULATOR,
                &["sim", "register", "another"],
                &["--kind", "simulator", "--avd", AVD],
            ),
            "--avd names an Android emulator's AVD",
        ),
    ]
}

/// A host with one device of each kind but a physical iPhone registered,
/// whose stand-ins list the simulator and, once the emulator is
/// registered, no Android device at all: the emulator is not running, so
/// what refuses a value typed for it has only its record to go by.
pub(super) fn a_host(tag: &str) -> Host {
    let host = Host::with_adb(tag, ADB);
    host.xcrun(&simulator(&host));
    let avds = host.dir.path().join("avd");
    std::fs::create_dir_all(&avds).unwrap();
    std::fs::write(avds.join(format!("{AVD}.ini")), "").unwrap();
    std::fs::create_dir_all(host.dir.path().join(".smix")).unwrap();
    for registered in [
        &[
            "sim",
            "register",
            SIM,
            "--device",
            SIMULATOR,
            "--kind",
            "simulator",
        ][..],
        &[
            "sim", "register", EMU, "--device", EMULATOR, "--kind", "emulator", "--avd", AVD,
        ],
        &[
            "sim",
            "register",
            PHONE,
            "--device",
            "MADEUPSERIAL01",
            "--kind",
            "physical-android",
        ],
    ] {
        done(&host, registered);
    }
    host.adb(NOTHING_RUNNING);
    host
}

/// What the host tools were asked that changes or starts something.
fn sent(host: &Host) -> Vec<String> {
    let reads = ["devices", "simctl list", "-s emulator-5998 emu avd name"];
    host.asked()
        .into_iter()
        .chain(host.asked_xcrun())
        .filter(|call| !reads.iter().any(|read| call.starts_with(read)))
        .collect()
}

#[test]
fn each_is_exit_two_before_anything_is_sent_and_one_object_with_its_cause() {
    let host = a_host("typed-for-another-kind");
    let table = lines();
    let driven: BTreeSet<String> = table
        .iter()
        .map(|(typed, ..)| typed.to_string())
        .chain(DRIVEN_ELSEWHERE.iter().map(|(typed, _)| typed.to_string()))
        .collect();
    assert_eq!(
        driven,
        declared(),
        "a command line for each declared refusal"
    );
    assert_eq!(declared().len(), 20);

    // the premise: the emulator is registered and not running, so a value
    // it does take is refused for the device's state, which is not usage
    let absent = host.run(&[
        "sim",
        "permission",
        "--device",
        EMU,
        "--app",
        "a.b",
        "camera",
        "grant",
    ]);
    assert_eq!(absent.status.code(), Some(1), "{}", text(&absent));
    assert!(text(&absent).contains("which is not running"));

    // a command with no path to the kind of device at all says that and
    // not which flag: nothing typed but the device is at fault, and the
    // kind is its record's. A phone never reaches `sim boot`'s flags
    let no_path = host.run(&["sim", "boot", "--device", PHONE, "--window"]);
    assert_eq!(no_path.status.code(), Some(1), "{}", text(&no_path));
    assert!(text(&no_path).contains(" cannot do this: "));

    let mut refused = 0;
    for (typed, line, says) in &table {
        let before = sent(&host);
        let out = host.run(line);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(USAGE), "{typed} {line:?}: {said}");
        assert!(said.contains(says), "{typed} {line:?}: {said}");
        assert!(out.stdout.is_empty(), "{typed} {line:?}: {said}");

        let json = host.run(&[&line[..], &["--json"]].concat());
        assert_eq!(json.status.code(), Some(USAGE), "{typed}: {}", text(&json));
        let answer = object(&json, typed);
        assert_eq!(answer["ok"], false, "{typed}: {answer}");
        assert_eq!(answer["cause"], "flow", "{typed}: {answer}");
        assert_eq!(answer["verb"], line[..2].join(" "), "{typed}: {answer}");
        let message = answer["message"].as_str().expect("a message");
        assert!(message.contains(says), "{typed}: {answer}");
        // the same keys as any command's failure
        assert_eq!(answer["code"], "DRIVER_ERROR", "{typed}: {answer}");
        let keys = answer.as_object().unwrap();
        for key in ["device", "hint", "visibleElements", "suggestions"] {
            assert!(keys.contains_key(key), "{typed}: no `{key}` in {answer}");
        }
        assert_eq!(keys.len(), 12, "{typed}: {answer}");

        assert_eq!(
            sent(&host),
            before,
            "{typed} {line:?} sent before it refused"
        );
        refused += 1;
    }
    // twenty-three, and `sim boot --window` for a simulator, which was taken
    // and did nothing: a simulator has no window for the flag to show
    assert_eq!(refused, 25);
}

/// `--window` typed for a simulator is refused by name, and the boot it
/// was typed on does not happen.
#[test]
fn window_typed_for_a_simulator_is_refused_and_boots_nothing() {
    let host = a_host("window-for-a-simulator");
    // smix boots a simulator with `simctl bootstatus -b`; `simctl boot`
    // would be one too
    let boots = |host: &Host| {
        host.asked_xcrun()
            .iter()
            .filter(|call| call.starts_with("simctl boot"))
            .count()
    };
    let out = host.run(&["sim", "boot", "--device", SIM, "--window"]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(USAGE), "{said}");
    assert!(said.contains("--window"), "{said}");
    assert!(said.contains("iOS simulator"), "{said}");
    assert!(!said.contains("booted:"), "{said}");
    assert_eq!(boots(&host), 0, "{:?}", host.asked_xcrun());

    // the same boot without the flag is one the stand-in records
    let plain = host.run(&["sim", "boot", "--device", SIM]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain));
    assert_eq!(boots(&host), 1, "{:?}", host.asked_xcrun());
}

/// A refusal of this kind is built in one place, which gives it its code:
/// every site names which it is, and none is left without a site.
#[test]
fn every_declared_refusal_is_built_somewhere_and_nowhere_by_another_name() {
    let mut named = Vec::new();
    for (path, body) in super::source_tree::files(&src(), "rs") {
        // the refusal's own module, and the error type's constructor of it
        let own = ["not_for_this_kind.rs", "error.rs", "error/build.rs"];
        if own.iter().any(|f| path.ends_with(f)) {
            continue;
        }
        for (_, after) in body
            .match_indices("not_for_this_kind(")
            .map(|(at, m)| (at, body[at + m.len()..].trim_start()))
        {
            let variant: String = after
                .trim_start_matches("Typed::")
                .trim_start_matches("Kind::")
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect();
            named.push((path.display().to_string(), variant));
        }
    }
    // two sites build three of them (a permission of the other platform,
    // either way round; `sim register`'s prefix and its AVD), so the sites
    // are two more than the twenty declared
    assert_eq!(named.len(), 22, "{named:?}");
    let built: BTreeSet<String> = named.into_iter().map(|(_, variant)| variant).collect();
    assert_eq!(built, declared());
}
