use super::{ScreenshotError, Unrecorded, decide_unrecorded, http_body, unrecorded_refusal};

#[test]
fn a_signal_that_reached_nobody_says_so() {
    let mut child = std::process::Command::new("true")
        .spawn()
        .expect("spawn true");
    child.wait().expect("reap true");
    let pid = child.id();
    let sent = super::signal(pid, "-INT");
    assert!(
        sent.as_ref()
            .is_err_and(|e| e.contains(&format!("pid {pid}"))),
        "expected Err naming pid {pid}, got {sent:?}"
    );
}

#[test]
fn an_http_body_starts_after_the_blank_line() {
    let resp = b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\n\r\n\x89PNG\r\n";
    assert_eq!(http_body(resp), Some(&b"\x89PNG\r\n"[..]));
    // A body may itself contain \r\n\r\n; only the first one ends the
    // headers, and a PNG is full of bytes that could be anything.
    let with_blanks = b"HTTP/1.1 200 OK\r\n\r\nAA\r\n\r\nBB";
    assert_eq!(http_body(with_blanks), Some(&b"AA\r\n\r\nBB"[..]));
    assert_eq!(http_body(b"no headers here"), None);
}

#[test]
fn screenshot_failure_names_a_different_fix_each() {
    // They read the same to someone holding an empty file — "no
    // screenshot" — and the things to do about them are unalike.
    let no_runner = ScreenshotError::NoRunner { port: 22087 }.to_string();
    assert!(no_runner.contains("smix runner up"), "{no_runner}");
    assert!(no_runner.contains("22087"), "{no_runner}");
    // the words every other call to a runner says it in, from the constant
    let start = format!(
        "{} http://127.0.0.1:22087: no runner is answering on port 22087, ",
        smix_runner_client::NEVER_ANSWERED
    );
    assert!(no_runner.starts_with(&start), "{no_runner}");

    let refused = ScreenshotError::Refused {
        status: 503,
        detail: "XCUIScreen returned no PNG representation".into(),
    }
    .to_string();
    assert!(refused.contains("503"), "{refused}");
    assert!(
        refused.contains("device or the session"),
        "a refusal must not read as a connection problem: {refused}"
    );

    let empty = ScreenshotError::Empty.to_string();
    assert!(
        empty.contains("nothing was written"),
        "the caller must know no file appeared: {empty}"
    );
}

#[test]
fn the_refusal_says_whose_it_might_be_and_how_to_proceed() {
    // Three things, and dropping any one turns a guard into an
    // obstacle: which process, that it may not be yours, and the
    // way through. A refusal missing the last one gets routed
    // around rather than obeyed.
    let msg = unrecorded_refusal(22087, &[4242]);
    assert!(msg.contains("4242"), "names no process: {msg}");
    assert!(
        msg.contains("another session"),
        "does not raise whose: {msg}"
    );
    assert!(
        msg.contains("smix runner down --runner-port 22087 --include-unrecorded"),
        "no way through: {msg}"
    );
    // And it must not claim to have done anything.
    for done in ["skipped", "ignored", "stopped", "closed"] {
        assert!(!msg.contains(done), "reads as handled ({done}): {msg}");
    }
}

#[test]
fn nothing_unrecorded_is_nothing_to_do() {
    assert_eq!(decide_unrecorded(vec![], false), Unrecorded::None);
    // Consent does not invent work.
    assert_eq!(decide_unrecorded(vec![], true), Unrecorded::None);
}

#[test]
fn an_unrecorded_session_is_reported_not_taken() {
    // The whole point: `runner up` refuses a port held by a runner
    // it has no record of, and `down` used to end exactly that
    // session without asking. Two commands, one situation, opposite
    // answers — and the quiet one was the dangerous one.
    assert_eq!(
        decide_unrecorded(vec![4242], false),
        Unrecorded::Reported(vec![4242])
    );
}

#[test]
fn consent_takes_it_down() {
    // Not "never" — `up`'s refusal points here, and a guard that
    // leaves someone with no way through gets worked around.
    assert_eq!(
        decide_unrecorded(vec![4242, 4243], true),
        Unrecorded::Taken(vec![4242, 4243])
    );
}

use super::*;
use std::fs;
use std::sync::Mutex;

const UDID: &str = "5D087114-ECB3-443C-8DDB-40EEF9CFB90C";

/// Serialize the resolver tests that mutate process-global env. Each
/// uses a test-only var name, but `set_var`/`remove_var` still churn
/// the shared environ table, so they hold this lock while doing so.
static ENV_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn xcodebuild_argv_targets_explicit_udid() {
    let argv = xcodebuild_argv_for(
        Path::new("/repo/swift-bridge/SmixRunner.xcodeproj"),
        UDID,
        RunnerTarget::Simulator,
    );
    assert_eq!(argv[0], "test");
    assert!(argv.contains(&"SmixRunner".to_string()));
    assert!(argv.iter().any(|a| a == &format!("id={UDID}")));
    assert!(!argv.iter().any(|a| a.contains("name=")));
    // Per-udid derivedDataPath keeps concurrent runners from
    // contending on the shared Xcode DerivedData lock.
    let derived_pos = argv
        .iter()
        .position(|a| a == "-derivedDataPath")
        .expect("argv missing -derivedDataPath");
    assert_eq!(
        argv[derived_pos + 1],
        format!(".smix/runner/derived-data-{UDID}")
    );
}

#[test]
fn runner_state_round_trips() {
    let st = RunnerState {
        pid: 4242,
        udid: UDID.into(),
        port: 22087,
        log: Some(PathBuf::from("/tmp/runner.log")),
        bundle: Some("com.example.app".into()),
        supervisor_pid: None,
    };
    let json = serde_json::to_string(&st).unwrap();
    let back: RunnerState = serde_json::from_str(&json).unwrap();
    assert_eq!(back, st);
}

/// `capsule up` and `runner up` bring the runner up by binding it
/// to a bundle, and binding launched — which restarts the app and
/// drops whatever screen had been navigated to. The runner has
/// understood `activate` since `LaunchModeResolver` was written and
/// nothing on this side ever set it, so the mode was unreachable.
#[test]
fn attaching_asks_the_runner_to_activate_rather_than_relaunch() {
    let relaunching = runner_env(Some("com.example.app"), false, 22087, false);
    assert!(
        !relaunching
            .iter()
            .any(|(k, _)| k == "TEST_RUNNER_SMIX_RUNNER_LAUNCH_MODE"),
        "the default must stay launch, or every existing flow changes"
    );

    let attaching = runner_env(Some("com.example.app"), false, 22087, true);
    let mode = attaching
        .iter()
        .find(|(k, _)| k == "TEST_RUNNER_SMIX_RUNNER_LAUNCH_MODE")
        .map(|(_, v)| v.as_str());
    assert_eq!(
        mode,
        Some("activate"),
        "the `TEST_RUNNER_` prefix is what makes xcodebuild surface \
         `SMIX_RUNNER_LAUNCH_MODE` inside the runner process"
    );
}

#[test]
fn runner_env_uses_test_runner_prefix() {
    let env = runner_env(Some("com.example.app"), false, 22087, false);
    let map: std::collections::HashMap<String, String> = env.iter().cloned().collect();
    assert_eq!(
        map.get("TEST_RUNNER_SMIX_RUNNER_TARGET_BUNDLE")
            .map(String::as_str),
        Some("com.example.app")
    );
    assert_eq!(
        map.get("TEST_RUNNER_SMIX_RUNNER_PORT").map(String::as_str),
        Some("22087")
    );
    let env_no_bundle = runner_env(None, false, 22090, false);
    // The version is unconditionally forwarded.
    assert_eq!(env_no_bundle.len(), 2);
    assert!(
        env_no_bundle
            .iter()
            .any(|(k, v)| k == "TEST_RUNNER_SMIX_RUNNER_PORT" && v == "22090")
    );
}

#[test]
fn runner_env_forwards_cli_version_for_health_echo() {
    // The CLI's own version reaches the runner via
    // TEST_RUNNER_SMIX_RUNNER_VERSION so /health can echo it and
    // the client can refuse boot on mismatch.
    let env = runner_env(None, false, 22087, false);
    let map: std::collections::HashMap<String, String> = env.into_iter().collect();
    assert_eq!(
        map.get("TEST_RUNNER_SMIX_RUNNER_VERSION")
            .map(String::as_str),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn runner_env_with_record_adds_enabled_var() {
    let env = runner_env(Some("com.example.app"), true, 22087, false);
    let map: std::collections::HashMap<String, String> = env.into_iter().collect();
    assert_eq!(
        map.get("TEST_RUNNER_SMIX_RUNNER_TARGET_BUNDLE")
            .map(String::as_str),
        Some("com.example.app")
    );
    assert_eq!(
        map.get("TEST_RUNNER_SMIX_RECORD_ENABLED")
            .map(String::as_str),
        Some("1")
    );
}

// Auto-sync regression tests. These lock in the behavior that
// closes the CLI-vs-runner distribution gap: on version drift OR
// missing version file, ensure_installed_runner_synced MUST extract
// the embedded tarball; on matching version it MUST be a no-op.

#[test]
fn ensure_installed_runner_synced_extracts_this_sources_tree() {
    let machine = tempfile::tempdir().expect("tempdir");
    let outcome = ensure_installed_runner_synced(machine.path()).expect("sync");
    let SyncOutcome::Extracted { dir, .. } = outcome else {
        panic!("the first sync must extract");
    };
    assert_eq!(
        dir,
        smix_runner_sources::tree_dir(machine.path(), smix_runner_sources::RunnerPlatform::Ios)
    );
    assert!(
        dir.join("SmixRunner.xcodeproj/project.pbxproj").exists(),
        "xcodeproj must land on disk after sync"
    );
    // Version *and* digest. The version alone was what let a
    // rebuilt tarball compare equal to an old tree between releases.
    assert_eq!(
        std::fs::read_to_string(dir.join(".smix-runner-version"))
            .unwrap()
            .trim(),
        smix_runner_sources::version_stamp()
    );
}

#[test]
fn a_bare_version_stamp_is_treated_as_stale() {
    // What every tree written before digests existed looks like.
    // Re-extracting one needlessly costs a second; trusting one
    // costs a device running code nobody can see in the repo.
    assert!(!smix_runner_sources::stamp_is_current(Some(
        smix_runner_sources::SOURCES_VERSION
    )));
    assert!(!smix_runner_sources::stamp_is_current(None));
    assert!(smix_runner_sources::stamp_is_current(Some(
        &smix_runner_sources::version_stamp()
    )));
    // And the digest must actually depend on the bytes, or this
    // whole change is decoration.
    assert!(
        smix_runner_sources::version_stamp()
            .contains(&format!("{:016x}", smix_runner_sources::sources_digest()))
    );
}

#[test]
fn ensure_installed_runner_synced_is_noop_when_current() {
    let machine = tempfile::tempdir().expect("tempdir");
    ensure_installed_runner_synced(machine.path()).expect("first sync");
    let outcome = ensure_installed_runner_synced(machine.path()).expect("second sync");
    assert!(
        matches!(outcome, SyncOutcome::AlreadyCurrent),
        "second call must be AlreadyCurrent, not Extracted"
    );
}

#[test]
fn switches_from_value_reads_only_present_keys() {
    // Schemaless read: only `autoOcrFallback` is set → the other
    // three stay `None`.
    let yaml = "switches:\n  autoOcrFallback: true\n";
    let value: serde_json::Value = serde_norway::from_str(yaml).unwrap();
    let sw = switches_from_value(&value);
    assert_eq!(sw.auto_ocr_fallback, Some(true));
    assert_eq!(sw.enable_ai_assertions, None);
    assert_eq!(sw.assert_screenshot_no_autorecord, None);
    assert_eq!(sw.launch_fresh_force_reinstall, None);
}

#[test]
fn switches_from_value_empty_when_no_block() {
    let value: serde_json::Value =
        serde_norway::from_str("interactiveProbe:\n  minIdentifierCount: 3\n").unwrap();
    assert_eq!(switches_from_value(&value), SwitchesConfig::default());
}

#[test]
fn resolve_switch_config_wins_over_env() {
    let _g = ENV_LOCK.lock().unwrap();
    let name = "SMIX_TEST_RESOLVE_CONFIG_WINS";
    // SAFETY: ENV_LOCK serializes env churn; the var name is unique
    // to this test.
    unsafe { std::env::set_var(name, "1") };
    // config=Some(false) must beat env=1, source Config, no warn.
    let r = resolve_switch(Some(false), name);
    assert!(!r.value);
    assert_eq!(r.source, SwitchSource::Config);
    unsafe { std::env::remove_var(name) };
}

#[test]
fn resolve_switch_env_used_when_no_config() {
    let _g = ENV_LOCK.lock().unwrap();
    let name = "SMIX_TEST_RESOLVE_ENV_USED";
    // SAFETY: as above.
    unsafe { std::env::set_var(name, "1") };
    let r = resolve_switch(None, name);
    assert!(r.value);
    assert_eq!(r.source, SwitchSource::Env);
    unsafe { std::env::remove_var(name) };
}

#[test]
fn resolve_switch_default_when_neither() {
    let _g = ENV_LOCK.lock().unwrap();
    let name = "SMIX_TEST_RESOLVE_DEFAULT";
    // SAFETY: as above — ensure the var is unset for this thread.
    unsafe { std::env::remove_var(name) };
    let r = resolve_switch(None, name);
    assert!(!r.value);
    assert_eq!(r.source, SwitchSource::Default);
}

#[test]
fn workspace_root_walks_up_to_smix_dir() {
    let scratch = tempfile::Builder::new()
        .prefix("smix-runner-ws-")
        .tempdir()
        .unwrap();
    // a `.smix` above the part the test owns stands for `~/.smix`
    fs::create_dir_all(scratch.path().join(".smix")).unwrap();
    let top = scratch.path().join("ws");
    let root = top.join("in");
    fs::create_dir_all(root.join(".smix")).unwrap();
    let nested = root.join("crates/smix-cli");
    fs::create_dir_all(&nested).unwrap();
    assert_eq!(workspace_root_up_to(&nested, Some(&top)).unwrap(), root);
    let outside = top.join("out");
    fs::create_dir_all(&outside).unwrap();
    assert_eq!(workspace_root_up_to(&outside, Some(&top)), None);
}

// --- port-scoped sweep -------------------------------------------

const RUNNER_APP_CMD: &str = "/Users/x/Library/Developer/CoreSimulator/Devices/\
5D087114-ECB3-443C-8DDB-40EEF9CFB90C/data/Containers/Bundle/Application/\
DAD42368-FF61-4237-9205-8C3E041D89A7/SmixRunnerUITests-Runner.app/SmixRunnerUITests-Runner";

#[test]
fn udid_read_off_the_runner_app_path() {
    assert_eq!(
        udid_from_device_path(RUNNER_APP_CMD).as_deref(),
        Some("5D087114-ECB3-443C-8DDB-40EEF9CFB90C")
    );
}

#[test]
fn udid_absent_when_the_path_is_not_under_a_device() {
    assert_eq!(
        udid_from_device_path("/usr/bin/some-server --port 22087"),
        None
    );
    assert_eq!(udid_from_device_path(""), None);
}

#[test]
fn xcodebuild_session_matched_by_the_sim_it_drives() {
    let cmd = format!(
        "/usr/bin/xcodebuild test -project /r/SmixRunner.xcodeproj -scheme SmixRunner \
         -destination platform=iOS Simulator,id={UDID}"
    );
    assert!(xcodebuild_drives_udid(&cmd, UDID));
    assert!(!xcodebuild_drives_udid(
        &cmd,
        "FFC57DAE-4B26-4B0C-9FAD-4F5735C0C2B1"
    ));
}

#[test]
fn a_non_xcodebuild_process_is_never_a_runner_session() {
    // Something else mentioning the same sim must not be swept: the
    // whole point of scoping is that we only ever stop our own
    // xcodebuild sessions.
    let cmd = format!("/usr/bin/log stream --predicate device == '{UDID}'");
    assert!(!xcodebuild_drives_udid(&cmd, UDID));
}
