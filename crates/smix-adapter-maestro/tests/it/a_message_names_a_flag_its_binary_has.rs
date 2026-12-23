//! A message that tells somebody which flag to pass names one the binary
//! that printed it takes.
//!
//! The flow entry is shared by `smix run` and by `smix-maestro test`, and
//! the two spell the app flag differently. `smix-maestro` told its user to
//! pass `--app`, which it refuses as an unknown argument.

use std::process::Command;

fn smix_maestro(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_smix-maestro"))
        // nothing listens on port 1 and the only adb fails: no adb server
        // or runner of the machine is asked, and no adb server is started
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("SMIX_RUNNER_PORT", "1")
        .env("ANDROID_HOME", super::no_adb_sdk::no_adb_sdk())
        .env_remove("ANDROID_SDK_ROOT")
        .args(args)
        .current_dir(dir)
        .env("SMIX_MACHINE_DIR", dir.join("machine"))
        .env_remove("SMIX_BUNDLE_ID")
        .env_remove("SMIX_UDID")
        .env_remove("SMIX_PLATFORM")
        .env_remove("SMIX_APPS_CONFIG")
        .output()
        .expect("run smix-maestro")
}

/// Every `--long-flag` a text mentions, in order, without duplicates.
fn flags_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
        if word.len() > 2 && word.starts_with("--") && !found.iter().any(|f| f == word) {
            found.push(word.to_string());
        }
    }
    found
}

#[test]
fn smix_maestro_with_no_app_names_its_own_flag() {
    let dir = tempfile::tempdir().expect("tempdir");
    let flow = dir.path().join("no-app.yaml");
    std::fs::write(&flow, "appId: ''\n---\n- assertTrue: ${1 == 1}\n").expect("write the flow");

    // the port is never dialled: the flow is read before any runner is
    let out = smix_maestro(
        dir.path(),
        &[
            "test",
            "no-app.yaml",
            "--platform",
            "ios",
            "--runner-port",
            "1",
        ],
    );
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(
        said.contains("declares no appId"),
        "this is not the refusal for a flow with no app:\n{said}"
    );

    let help = smix_maestro(dir.path(), &["test", "--help"]);
    let takes = flags_in(&String::from_utf8_lossy(&help.stdout));
    assert!(
        takes.iter().any(|f| f == "--bundle-id"),
        "the help was not read: {takes:?}"
    );

    let named = flags_in(&said);
    assert_eq!(
        named.len(),
        1,
        "the refusal names one flag, the one that supplies the app: {named:?}\n{said}"
    );
    for flag in &named {
        assert!(
            takes.contains(flag),
            "smix-maestro told its user to pass {flag}, which `smix-maestro test` \
             does not take (it takes {takes:?}):\n{said}"
        );
    }
}
