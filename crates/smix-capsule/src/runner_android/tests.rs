#[test]
fn two_runner_starts_at_once_build_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    let tree = tempfile::tempdir().expect("tempdir");
    let dir = tree.path().to_path_buf();
    let builds = Arc::new(AtomicUsize::new(0));
    let start = Arc::new(Barrier::new(2));
    let racers: Vec<_> = (0..2)
        .map(|_| {
            let (dir, builds, start) = (dir.clone(), builds.clone(), start.clone());
            std::thread::spawn(move || {
                start.wait();
                super::ensure_built(&dir, "abc", |d| {
                    builds.fetch_add(1, Ordering::SeqCst);
                    // long enough that an unguarded second start
                    // would find no stamp and build too
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    let apk =
                        d.join("app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk");
                    std::fs::create_dir_all(apk.parent().unwrap()).unwrap();
                    std::fs::write(&apk, b"apk").unwrap();
                    Ok(apk)
                })
            })
        })
        .collect();
    let built: Vec<bool> = racers
        .into_iter()
        .map(|r| r.join().expect("no panic").expect("ok").1)
        .collect();
    assert_eq!(
        builds.load(Ordering::SeqCst),
        1,
        "gradle ran in the tree twice"
    );
    assert_eq!(built.iter().filter(|b| **b).count(), 1, "{built:?}");
}

/// The log of a runner brought up while `uiautomator events` held the
/// connection, emulator-5554, API 36: the cause is on line 4, above a
/// stack trace longer than the tail the error prints.
const TAKEN_LOG: &str = "dev.smix.runner.RunnerTest:\n\
    Error in runServerForever(dev.smix.runner.RunnerTest):\n\
    java.lang.IllegalStateException: UiAutomationService android.accessibilityservice.IAccessibilityServiceClient$Stub$Proxy@a551ee5already registered!\n\
    \tat android.os.Parcel.createExceptionOrNull(Parcel.java:3381)\n\
    INSTRUMENTATION_RESULT: shortMsg=Process crashed.\n";

#[test]
fn a_machine_with_no_sdk_is_told_where_smix_looked() {
    let said = no_sdk(&[(
        PathBuf::from("/Users/me/Library/Android/sdk"),
        smix_adb::AdbSource::DefaultSdk,
    )]);
    assert!(said.contains("/Users/me/Library/Android/sdk"), "{said}");
    assert!(said.contains("ANDROID_HOME"), "{said}");
    assert!(no_sdk(&[]).contains("neither ANDROID_HOME"));
}

#[test]
fn a_taken_uiautomation_connection_is_named() {
    let why = instrumentation_ended_because(TAKEN_LOG).expect("named");
    assert!(why.contains("Another UiAutomation client"), "{why}");
}

/// A release gate's bring-up, emulator-5554, machine load about 20.
const ATTACH_LOG: &str = "INSTRUMENTATION_RESULT: longMsg=Process ProcessRecord{ad1602d 21799:dev.smix.runner.test/u0a224} failed to attach\n\
    INSTRUMENTATION_RESULT: shortMsg=failed to attach\n\
    INSTRUMENTATION_CODE: 0\n";

#[test]
fn a_process_that_did_not_attach_is_named() {
    let why = instrumentation_ended_because(ATTACH_LOG).expect("named");
    assert!(why.contains("did not attach"), "{why}");
    assert!(
        !instrumentation_ended_because(TAKEN_LOG)
            .expect("named")
            .contains("attach"),
        "each log is named for its own cause"
    );
}

#[test]
fn a_crash_for_another_reason_is_not_called_a_taken_connection() {
    let other = "java.lang.IllegalStateException: already registered!\n\
        UiAutomationService started\n";
    assert_eq!(instrumentation_ended_because(other), None);
    assert_eq!(instrumentation_ended_because(""), None);
}
use super::*;

#[test]
fn forward_maps_the_host_port_onto_the_device_side_28080() {
    assert_eq!(
        forward_argv(22093),
        vec!["forward", "tcp:22093", "tcp:28080"]
    );
}

fn pm_list(code: i32, stdout: &str) -> std::io::Result<std::process::Output> {
    use std::os::unix::process::ExitStatusExt;
    Ok(std::process::Output {
        status: std::process::ExitStatus::from_raw(code << 8),
        stdout: stdout.as_bytes().to_vec(),
        stderr: b"error: device offline".to_vec(),
    })
}

#[test]
fn a_package_list_that_could_not_be_read_is_not_an_answer() {
    let pkg = "dev.smix.runner.test";
    let unrun = installed_from(Err(std::io::Error::other("no adb")), pkg);
    assert!(
        unrun.as_ref().is_err_and(|e| e.contains("no adb")),
        "expected Err for an adb that did not start, got {unrun:?}"
    );
    let failed = installed_from(pm_list(1, ""), pkg);
    assert!(
        failed.as_ref().is_err_and(|e| e.contains("device offline")),
        "expected Err for a non-zero pm list, got {failed:?}"
    );
    let there = format!("package:{pkg}.extra\npackage:{pkg}\n");
    assert_eq!(installed_from(pm_list(0, &there), pkg), Ok(true));
    let prefix_only = format!("package:{pkg}.extra\n");
    assert_eq!(installed_from(pm_list(0, &prefix_only), pkg), Ok(false));
}

#[test]
fn the_device_side_port_matches_what_the_kotlin_runner_compiles_in() {
    let kt = include_str!(
        "../../../../android-runner/app/src/androidTest/kotlin/dev/smix/runner/RunnerTest.kt"
    );
    assert!(
        kt.contains(&format!("const val PORT = {DEFAULT_ANDROID_PORT}")),
        "the runner listens on a port this crate no longer forwards to"
    );
}
