mod a_list_not_read;
mod said_in_process;
mod still;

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

/// What a log holding `text` says, read from a file as the bring-up reads
/// the instrumentation's.
fn ended_because_of(text: &str) -> EndedBecause {
    let dir = tempfile::tempdir().expect("tempdir");
    let log = dir.path().join("runner.log");
    std::fs::write(&log, text).expect("a log");
    instrumentation_ended_because(&log)
}

#[test]
fn a_log_that_could_not_be_read_is_unread_with_the_systems_words() {
    let dir = tempfile::tempdir().expect("tempdir");
    // a directory where the log is, and no file at all
    let cases = [
        (dir.path().to_path_buf(), "Is a directory (os error 21)"),
        (
            dir.path().join("none.log"),
            "No such file or directory (os error 2)",
        ),
    ];
    let mut read = 0;
    for (log, words) in cases {
        let because = instrumentation_ended_because(&log);
        assert_eq!(because, EndedBecause::Unread(words.into()), "{log:?}");
        assert_eq!(
            because.says().as_deref(),
            Some(format!("The instrumentation's log could not be read: {words}.").as_str())
        );
        read += 1;
    }
    assert_eq!(read, 2);
}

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
    assert_eq!(ended_because_of(TAKEN_LOG), EndedBecause::AnotherClient);
    let why = EndedBecause::AnotherClient.says().expect("in words");
    assert!(why.contains("Another UiAutomation client"), "{why}");
}

/// A release gate's bring-up, emulator-5554, machine load about 20.
const ATTACH_LOG: &str = "INSTRUMENTATION_RESULT: longMsg=Process ProcessRecord{ad1602d 21799:dev.smix.runner.test/u0a224} failed to attach\n\
    INSTRUMENTATION_RESULT: shortMsg=failed to attach\n\
    INSTRUMENTATION_CODE: 0\n";

#[test]
fn a_process_that_did_not_attach_is_named() {
    assert_eq!(ended_because_of(ATTACH_LOG), EndedBecause::DidNotAttach);
    let why = EndedBecause::DidNotAttach.says().expect("in words");
    assert!(why.contains("did not attach"), "{why}");
}

#[test]
fn a_log_naming_no_known_cause_is_unrecognised() {
    // the words of both causes, but not the lines Android writes
    let other = "java.lang.IllegalStateException: already registered!\n\
        UiAutomationService started\n\
        longMsg=failed to attach soon\n";
    for log in [other, ""] {
        assert_eq!(ended_because_of(log), EndedBecause::Unrecognised, "{log:?}");
    }
    assert_eq!(EndedBecause::Unrecognised.says(), None);
}
use super::*;

#[test]
fn forward_maps_the_host_port_onto_the_device_side_28080() {
    const CASE: &str = "SMIX_TEST_ANDROID_FORWARD";
    let serial = "emulator-6554";
    if std::env::var_os(CASE).is_some() {
        up::install_and_forward(serial, Path::new("sample.apk"), 22093).unwrap();
        let receipt = forwards::remove_our_forwards(serial);
        assert_eq!(receipt.closed, [22093]);
        assert!(receipt.failed.is_empty());
        assert_eq!(receipt.unread, None);
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let sdk = tmp.path().join("platform-tools");
    std::fs::create_dir(&sdk).unwrap();
    let adb = sdk.join("adb");
    std::fs::write(&adb, r#"#!/bin/sh
echo "$*" >> calls
case "$*" in
  '-s emulator-6554 install -r -t sample.apk'|'-s emulator-6554 forward tcp:22093 tcp:28080'|'-s emulator-6554 forward --remove tcp:22093') exit 0 ;;
  '-s emulator-6554 forward --list') printf '%s\n' 'emulator-6554 tcp:22093 tcp:28080' 'emulator-65540 tcp:22094 tcp:28080' ;;
  *) exit 1 ;;
esac
"#).unwrap();
    std::fs::set_permissions(adb, std::fs::Permissions::from_mode(0o755)).unwrap();
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "runner_android::tests::forward_maps_the_host_port_onto_the_device_side_28080",
        ])
        .current_dir(tmp.path())
        .env("ANDROID_HOME", tmp.path())
        // nothing listens on port 1: the machine's adb server, which lists
        // its real emulators and their forwards, is not asked
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env(CASE, "1")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    let calls = std::fs::read_to_string(tmp.path().join("calls")).unwrap();
    assert_eq!(calls.lines().count(), 4);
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

fn answer(declared: &str, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\nContent-Length: {declared}\r\n\r\n{body}").into_bytes()
}

#[test]
fn an_answer_has_arrived_once_the_declared_length_is_read() {
    assert_eq!(arrived(b"HTTP/1.1 200 OK\r\nContent-Le"), Ok(false));
    assert_eq!(arrived(b"HTTP/1.1 200 OK\r\n\r\n{}"), Ok(false));
    assert_eq!(arrived(&answer("2", "{")), Ok(false));
    assert_eq!(arrived(&answer("2", "{}")), Ok(true));
    assert_eq!(arrived(&answer("0", "")), Ok(true));
}

/// A length no answer can have used to overflow the sum it was added
/// into: a panic in a debug build, and in a release build a small number
/// that ended the read at once.
#[test]
fn a_length_no_answer_can_have_is_named_rather_than_added() {
    let raw = answer(&usize::MAX.to_string(), "{}");
    let head = raw.len() - 2;
    let refused = arrived(&raw).expect_err("usize::MAX after a head overflows");
    assert_eq!(
        refused,
        NoBody::ImpossibleLength {
            head,
            declared: usize::MAX
        }
    );
    let said = refused.to_string();
    assert!(
        said.contains("impossible Content-Length") && said.contains(&usize::MAX.to_string()),
        "{said}"
    );
    // the largest length that still fits is waited for, not refused
    assert_eq!(
        arrived(&answer(&(usize::MAX - head).to_string(), "{}")),
        Ok(false)
    );
}
