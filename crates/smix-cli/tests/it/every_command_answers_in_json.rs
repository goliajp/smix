//! Every command answers in JSON, as one object with `ok` in it.
//!
//! A script that drove smix read prose from most commands and a bare array
//! from a few, so it could not tell "the list is empty" from "the command
//! failed and printed nothing". Each command now takes `--json`, and what
//! it prints is one object: its own fields and `ok` on the same level.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::one_name_per_meaning::{has_long, leaves};
use std::path::Path;

/// The commands that cannot answer in an object: one hands through what
/// simctl prints, two stay in the foreground until killed, one speaks a
/// hook's protocol on stdin and its exit code.
const NO_JSON: [&str; 4] = [
    "guard lifecycle",
    "runner forward",
    "runner supervise",
    "sim exec",
];

#[test]
fn every_leaf_command_takes_json_but_four() {
    let leaves = leaves();
    let without: Vec<String> = leaves
        .iter()
        .filter(|(_, help)| !has_long(help, "json"))
        .map(|(path, _)| path.join(" "))
        .collect();
    let unexpected: Vec<String> = without
        .iter()
        .filter(|path| !NO_JSON.contains(&path.as_str()))
        .map(|path| format!("`smix {path}` has no --json"))
        .collect();
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
    assert_eq!(without, NO_JSON, "the commands without --json");
    assert_eq!(leaves.len() - without.len(), 96, "commands with --json");
}

#[test]
fn a_command_without_json_says_why() {
    let saying: Vec<String> = leaves()
        .iter()
        .filter(|(_, help)| {
            help.lines()
                .filter_map(|l| l.strip_prefix("No --json:"))
                .any(|why| !why.trim().is_empty())
        })
        .map(|(path, _)| path.join(" "))
        .collect();
    assert_eq!(saying, NO_JSON);
}

/// Write `script` at `path` as an executable.
///
/// A child writes it. A file this process opens for writing is also held
/// open, until its exec, by any child another test's thread forks in the
/// meantime, and Linux refuses to exec a file that is open for writing.
pub(super) fn executable(path: &Path, script: &str) {
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(path)
        .arg(script)
        .status()
        .expect("sh runs");
    assert!(wrote.success(), "{}: {wrote}", path.display());
}

const SIMULATOR: &str = "0F0F0F0F-0000-4000-8000-00000000FA4E";
pub(super) const EMULATOR: &str = "emulator-5998";

/// Stand-ins for the two host tools, each knowing one device that is off
/// or unasked: the listing then has rows on a host with neither tool.
pub(super) fn host_tools(dir: &Path) -> (String, std::path::PathBuf) {
    let sdk = dir.join("sdk");
    let tools = sdk.join("platform-tools");
    std::fs::create_dir_all(&tools).expect("the temp dir is writable");
    executable(
        &tools.join("adb"),
        &format!(
            "#!/bin/sh\n\
             if [ \"$1\" = devices ]; then\n\
             echo 'List of devices attached'\n\
             echo '{EMULATOR}          offline transport_id:1'\n\
             exit 0\n\
             fi\n\
             echo 14\n"
        ),
    );
    executable(
        &dir.join("xcrun"),
        &format!(
            "#!/bin/sh\n\
             echo '{{\"devices\":{{\"com.apple.CoreSimulator.SimRuntime.iOS-26-5\":[{{\
             \"udid\":\"{SIMULATOR}\",\"name\":\"stand-in phone\",\"state\":\"Shutdown\",\
             \"isAvailable\":true,\
             \"deviceTypeIdentifier\":\"com.apple.CoreSimulator.SimDeviceType.iPhone-16\"}}]}}}}'\n"
        ),
    );
    let path = format!("{}:{}", dir.display(), super::xcrun_stand_in::host_path());
    (path, sdk)
}

/// Every key of every object under `value`, with the path to it.
fn keys(value: &serde_json::Value, at: &str, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(o) => {
            for (k, v) in o {
                let here = format!("{at}.{k}");
                keys(v, &here, out);
                out.push(here);
            }
        }
        serde_json::Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                keys(v, &format!("{at}[{i}]"), out);
            }
        }
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => {}
    }
}

#[test]
fn sim_list_prints_an_object_with_its_devices_in_it() {
    let m = machine("json-sim-list");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    let out = smix(&m, &["sim", "list", "--json"])
        .env("PATH", path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .current_dir(bin.path())
        .output()
        .expect("smix runs");
    assert!(out.status.success(), "{}", text(&out));
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("sim list --json is not JSON ({e}): {}", text(&out)));
    assert!(
        said.is_object(),
        "`smix sim list --json` printed an array, not an object: {said}"
    );
    assert_eq!(said["ok"], true, "{said}");
    let devices = said["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("no `devices` array: {said}"));
    assert_eq!(devices.len(), 2, "one simulator and one emulator: {said}");
    let mut kinds = Vec::new();
    for row in devices {
        for key in ["id", "kind", "udid", "name", "platform"] {
            assert!(row[key].is_string(), "a row without `{key}`: {row}");
        }
        assert_eq!(row["id"], row["udid"], "{row}");
        kinds.push((
            row["id"].as_str().expect("checked above"),
            row["kind"].as_str().expect("checked above"),
        ));
    }
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [(SIMULATOR, "simulator"), (EMULATOR, "emulator")],
        "{said}"
    );
    let simulator = devices
        .iter()
        .find(|row| row["id"] == SIMULATOR)
        .expect("counted above");
    assert_eq!(simulator["isAvailable"], true, "{simulator}");
    let mut all = Vec::new();
    keys(&said, "", &mut all);
    let snake: Vec<&String> = all.iter().filter(|k| k.contains('_')).collect();
    assert!(snake.is_empty(), "keys that are not camelCase: {snake:?}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// The recorded devices are listed in an object, and a row's kind is
/// spelled as every other listing spells it.
#[test]
fn the_registered_listing_is_an_object_too() {
    let m = machine("json-sim-list-registered");
    // away from any checkout, whose own registry the listing would fold in
    let here = |args: &[&str]| {
        smix(&m, args)
            .env("HOME", &m)
            .env_remove("SMIX_SIMS_JSON")
            .current_dir(&m)
            .output()
            .expect("smix runs")
    };
    let listed = || {
        let out = here(&["sim", "list", "--registered", "--json"]);
        assert!(out.status.success(), "{}", text(&out));
        let said: serde_json::Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", text(&out)));
        assert!(
            said.is_object(),
            "`smix sim list --registered --json` printed an array, not an object: {said}"
        );
        assert_eq!(said["ok"], true, "{said}");
        said
    };
    assert_eq!(listed()["devices"], serde_json::json!([]));

    let phone = "00008999-000A00000000001E";
    let registered = here(&[
        "sim",
        "register",
        "made-up-phone",
        "--device",
        phone,
        "--kind",
        "physical-ios",
    ]);
    assert!(registered.status.success(), "{}", text(&registered));
    let said = listed();
    let rows = said["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("no `devices` array: {said}"));
    assert_eq!(rows.len(), 1, "{said}");
    assert_eq!(rows[0]["id"], phone, "{said}");
    assert_eq!(rows[0]["udid"], phone, "{said}");
    assert_eq!(rows[0]["alias"], "made-up-phone", "{said}");
    assert_eq!(rows[0]["kind"], "physical-ios", "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command whose text was all it had prints the object instead of the
/// text, and a command that fails says so in the object as well as in its
/// exit code.
#[test]
fn a_command_that_had_only_prose_prints_one_object() {
    let m = machine("json-prose");
    let asked: [(&[&str], bool); 2] = [
        (
            &["lease", "scope", "s", "--device", EMULATOR, "--json"],
            true,
        ),
        (&["lease", "scope", "s", "--remove", "--json"], true),
    ];
    let mut read = 0;
    for (args, ok) in asked {
        let out = smix(&m, args).output().expect("smix runs");
        let said: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "`smix {}` did not print one JSON object ({e}): {}",
                args.join(" "),
                text(&out)
            )
        });
        assert!(said.is_object(), "{args:?}: {said}");
        assert_eq!(said["ok"], ok, "{args:?}: {said}");
        assert_eq!(out.status.success(), ok, "{args:?}: {}", text(&out));
        read += 1;
    }
    assert_eq!(read, 2);
    let failed = smix(
        &m,
        &[
            "lease",
            "release",
            "--scope",
            "nobody-declared",
            "--holder",
            "a",
            "--json",
        ],
    )
    .output()
    .expect("smix runs");
    assert!(!failed.status.success(), "{}", text(&failed));
    let said: serde_json::Value = serde_json::from_slice(&failed.stdout).unwrap_or_else(|e| {
        panic!(
            "a failed command did not print one JSON object ({e}): {}",
            text(&failed)
        )
    });
    assert_eq!(said["ok"], false, "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A picture on stdout and an object on stdout cannot both be read.
#[test]
fn a_screenshot_to_stdout_with_json_is_refused_by_name() {
    let m = machine("json-screenshot");
    let out = smix(
        &m,
        &["sim", "screenshot", "--device", EMULATOR, "-", "--json"],
    )
    .output()
    .expect("smix runs");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    // what is on stdout is the refusal's object and no picture
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON object ({e}): {}", text(&out)));
    assert_eq!(said["ok"], false, "{said}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("smix sim screenshot") && err.contains("--json") && err.contains("stdout"),
        "the refusal does not name the command, the flag and stdout: {err}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// `--format` chose between prose, JSON and JUnit; `--json` and `--junit`
/// are what it became, and a run that reaches no runner still answers in
/// one object.
#[test]
fn a_run_answers_in_one_object_without_underscored_keys() {
    let m = machine("json-run");
    let flow = m.join("flow.yaml");
    std::fs::write(&flow, "appId: com.example.app\n---\n- tapOn: \"x\"\n").unwrap();
    let flow = flow.to_str().expect("a temp path is UTF-8");
    let nobody = super::nobody_listens::nobody_listens();
    let args = [
        "run",
        flow,
        "--json",
        "--platform",
        "android",
        "--runner-port",
        &nobody,
    ];
    let out = smix(&m, &args)
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    assert_ne!(
        out.status.code(),
        Some(2),
        "`smix run --json` is not a flag: {}",
        text(&out)
    );
    assert!(
        !out.status.success(),
        "nothing listens there: {}",
        text(&out)
    );
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("run --json is not one JSON object ({e}): {}", text(&out)));
    // the flow's own report, not a bare `{ok, verb}`
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["flow"], flow, "{said}");
    assert_eq!(said["runOutcome"], "failure", "{said}");
    assert!(
        said["error"].as_str().is_some_and(|e| e.contains(&*nobody)),
        "the report does not say which runner did not answer: {said}"
    );
    assert!(said.get("verb").is_none(), "{said}");
    let mut all = Vec::new();
    keys(&said, "", &mut all);
    assert_eq!(said["cause"], "host", "{said}");
    assert_eq!(
        said[smix_driver::chain::FIELD],
        serde_json::json!([]),
        "{said}"
    );
    assert_eq!(all.len(), 6, "{said}");
    let snake: Vec<&String> = all.iter().filter(|k| k.contains('_')).collect();
    assert!(snake.is_empty(), "keys that are not camelCase: {snake:?}");

    let junit = smix(&m, &["run", flow, "--junit", "--check"])
        .output()
        .expect("smix runs");
    assert_ne!(
        junit.status.code(),
        Some(2),
        "`smix run --junit` is not a flag: {}",
        text(&junit)
    );
    std::fs::remove_dir_all(&m).unwrap();
}
