use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launch_uses_the_component_for_the_resolved_class() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        r#"#!/bin/sh
set -eu
case "$4" in
  cmd) cat "$(dirname "$0")/brief" ;;
  am) printf '%s\n' "$@" > "$(dirname "$0")/start"; echo 'Status: ok' ;;
  *) exit 1 ;;
esac
"#,
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    let package = "dev.smix.fixture.variant";
    for class in ["dev.smix.fixture.variant.Main", "dev.smix.fixture.Main"] {
        fs::write(dir.path().join("brief"), format!("{package}/{class}\n")).unwrap();
        control.launch("test-serial", package).await.unwrap();
        let start = fs::read_to_string(dir.path().join("start")).unwrap();
        let args: Vec<_> = start.lines().collect();
        assert_eq!(
            args[..7],
            ["-s", "test-serial", "shell", "am", "start", "-W", "-n"]
        );
        let (app, activity) = args[7].split_once('/').unwrap();
        assert_eq!(app, package);
        let expanded = if activity.starts_with('.') {
            format!("{app}{activity}")
        } else {
            activity.to_string()
        };
        assert_eq!(expanded, class);
    }
}

/// A flow's `launchApp` with no configured activity starts the launcher the
/// device names, whole, also for a class outside the applicationId.
#[cfg(unix)]
#[tokio::test]
async fn a_launch_with_arguments_and_no_activity_starts_the_class_the_device_names() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        r#"#!/bin/sh
set -eu
case "$4" in
  cmd) echo 'com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity' ;;
  am) printf '%s\n' "$@" > "$(dirname "$0")/start"; echo 'Status: ok' ;;
  *) exit 1 ;;
esac
"#,
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    control
        .launch_with_args("test-serial", "com.qualcomm.insight.cpplus", &[], None)
        .await
        .unwrap();
    let start = fs::read_to_string(dir.path().join("start")).unwrap();
    let args: Vec<_> = start.lines().collect();
    assert_eq!(
        args[..8],
        [
            "-s",
            "test-serial",
            "shell",
            "am",
            "start",
            "-W",
            "-n",
            "com.qualcomm.insight.cpplus/com.qualcomm.insight.nativeapp.MainActivity"
        ]
    );
}

/// Arguments are pairs, a name and its value; one without a value was
/// dropped and the app started without it.
#[cfg(unix)]
#[tokio::test]
async fn arguments_that_do_not_pair_are_refused_before_adb_is_asked() {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        "#!/bin/sh\necho \"$*\" >> \"$(dirname \"$0\")/asked\"\necho 'Status: ok'\n",
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    let launch = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
        let control = &control;
        async move {
            control
                .launch_with_args("test-serial", "com.example.app", &args, Some(".Main"))
                .await
        }
    };
    for odd in [&["--debug"][..], &["mode", "fast", "--verbose"]] {
        let refused = launch(odd).await.expect_err("an argument has no value");
        let DeviceControlError::NotForThisKind { why } = &refused else {
            panic!("{odd:?}: {refused:?}");
        };
        let last = odd.last().unwrap();
        assert!(why.contains(&format!("`{last}`")), "{why}");
        assert!(!dir.path().join("asked").exists(), "{odd:?} reached adb");
    }
    launch(&["mode", "fast"]).await.expect("a pair");
    assert!(dir.path().join("asked").exists());
}

/// adb hands the device's shell one line, its words joined by spaces; what
/// that shell makes of it is what `am` gets.
#[cfg(unix)]
#[tokio::test]
async fn an_argument_reaches_am_as_it_was_written() {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    super::a_device_still_starting_tests::write_executable(
        &adb,
        r#"#!/bin/sh
shift 3
cd "$(dirname "$0")"
am() { for a in "$@"; do printf '%s\0' "$a"; done > got; echo 'Status: ok'; }
eval "$*"
"#,
    );
    let control = AndroidDeviceControl::with_client(AdbClient::with_binary(adb.to_string_lossy()));
    let args = [
        "greeting",
        "two  words",
        "quoted",
        "it's \"so\"",
        "shell",
        "$HOME `id` ; true & * > x",
        "-empty",
        "",
        "lines",
        "a\nb",
    ];
    let given: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    control
        .launch_with_args(
            "test-serial",
            "com.example.app",
            &given,
            Some(".Main$Inner"),
        )
        .await
        .unwrap();
    let got = std::fs::read_to_string(dir.path().join("got")).unwrap();
    let mut want = vec!["start", "-W", "-n", "com.example.app/.Main$Inner"];
    for pair in args.chunks(2) {
        want.extend(["--es", pair[0], pair[1]]);
    }
    let got: Vec<&str> = got.strip_suffix('\0').unwrap().split('\0').collect();
    assert_eq!(got, want);
}
