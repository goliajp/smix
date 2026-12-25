//! What the launcher lookup concludes from each way a device answers:
//! a system that is not answering yet is not an app without a launcher,
//! and a user still being unlocked is not a credential nobody entered.
#![cfg(unix)]

use smix_adb::{AdbClient, AdbError, Launcher, Reading};

const RESOLVE: &str =
    "cmd package resolve-activity --brief -c android.intent.category.LAUNCHER example.app";
const USER: &str = "dumpsys user";
const BOOTED: &str = "getprop sys.boot_completed";
const LOCK_SETTINGS: &str = "dumpsys lock_settings";
const PACKAGE: &str = "dumpsys package example.app";
const LISTED: &str = "pm list packages";

/// What `lookup_launcher` concludes from a device whose shell answers each
/// query with the given script lines; a query the script does not name
/// exits 91.
async fn lookup(answers: &[(&str, &str)]) -> Result<Launcher, AdbError> {
    let dir = tempfile::tempdir().unwrap();
    let adb = dir.path().join("adb");
    let mut script = String::from(
        "#!/bin/sh\n[ \"$*\" = version ] && exit 0\n\
         [ \"$1\" = -s ] && [ \"$2\" = handset ] && [ \"$3\" = shell ] || exit 90\n\
         shift 3\ncase \"$*\" in\n",
    );
    for (query, lines) in answers {
        script.push_str(&format!("'{query}')\n{lines} ;;\n"));
    }
    script.push_str("*) exit 91 ;;\nesac\n");
    // a child writes it: a file this process opens for writing is also held
    // open, until its exec, by any child another test's thread forks in the
    // meantime, and Linux refuses to exec a file that is open for writing
    let wrote = std::process::Command::new("/bin/sh")
        .args(["-c", "printf %s \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&adb)
        .arg(&script)
        .status()
        .unwrap();
    assert!(wrote.success(), "{wrote}");
    AdbClient::with_binary(adb.to_str().unwrap())
        .lookup_launcher("handset", "example.app")
        .await
}

fn reading(query: &str, answer: &str) -> Reading {
    Reading {
        query: query.into(),
        answer: answer.into(),
    }
}

const NO_PACKAGE_SERVICE: &str = "echo \"cmd: Can't find service: package\" >&2; exit 20";
// dumpsys says a missing service on stderr and exits 0
const NO_SERVICE_EXIT_0: &str = "echo \"Can't find service: package\" >&2";
const NO_ACTIVITY: &str = "echo 'No activity found'";
const UNLOCKED: &str = "echo '  Started users state: [0=RUNNING_UNLOCKED]'";
const LOCKED: &str = "echo '  Started users state: [0=RUNNING_LOCKED]'";
const DESCRIBED_WITHOUT_A_TABLE: &str =
    "echo 'Packages:'; echo '  Package [example.app] (fb0956):'; echo '    userId=10190'";

#[tokio::test]
async fn services_that_are_not_there_are_a_device_still_starting() {
    let result = lookup(&[
        (RESOLVE, NO_PACKAGE_SERVICE),
        (USER, "echo \"Can't find service: user\" >&2"),
        (PACKAGE, NO_SERVICE_EXIT_0),
    ])
    .await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "exit 20 with \"cmd: Can't find service: package\""),
            reading(USER, "\"Can't find service: user\""),
            reading(PACKAGE, "\"Can't find service: package\""),
        ])
    );
}

#[tokio::test]
async fn three_empty_answers_are_a_device_still_starting() {
    let result = lookup(&[(RESOLVE, "true"), (USER, "true"), (PACKAGE, "true")]).await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "nothing"),
            reading(USER, "nothing"),
            reading(PACKAGE, "nothing"),
        ])
    );
}

#[tokio::test]
async fn a_package_service_that_exits_non_zero_for_want_of_itself_is_a_device_still_starting() {
    let result = lookup(&[
        (RESOLVE, NO_ACTIVITY),
        (USER, UNLOCKED),
        (PACKAGE, "echo \"Can't find service: package\" >&2; exit 20"),
    ])
    .await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "\"No activity found\""),
            reading(USER, "\"Started users state: [0=RUNNING_UNLOCKED]\""),
            reading(PACKAGE, "exit 20 with \"Can't find service: package\""),
        ])
    );
}

#[tokio::test]
async fn a_user_still_being_unlocked_is_not_a_credential_nobody_entered() {
    let result = lookup(&[
        (RESOLVE, NO_ACTIVITY),
        (USER, "echo '  Started users state: [0=RUNNING_UNLOCKING]'"),
    ])
    .await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "\"No activity found\""),
            reading(USER, "\"Started users state: [0=RUNNING_UNLOCKING]\""),
        ])
    );
}

#[tokio::test]
async fn a_user_still_being_started_is_a_device_still_starting() {
    let result = lookup(&[
        (RESOLVE, NO_ACTIVITY),
        (USER, "echo '  Started users state: [0=BOOTING]'"),
    ])
    .await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "\"No activity found\""),
            reading(USER, "\"Started users state: [0=BOOTING]\""),
        ])
    );
}

#[tokio::test]
async fn a_locked_user_is_a_credential_only_where_a_booted_device_names_one() {
    let booting = lookup(&[(RESOLVE, NO_ACTIVITY), (USER, LOCKED), (BOOTED, "echo")]).await;
    assert_eq!(
        booting.unwrap(),
        Launcher::NotStarted(vec![
            reading(RESOLVE, "\"No activity found\""),
            reading(USER, "\"Started users state: [0=RUNNING_LOCKED]\""),
            reading(BOOTED, "nothing"),
        ])
    );
    let locked_with = |lock_settings: &'static str| {
        let answers = [
            (RESOLVE, NO_ACTIVITY),
            (USER, LOCKED),
            (BOOTED, "echo 1"),
            (LOCK_SETTINGS, lock_settings),
        ];
        async move { lookup(&answers).await.unwrap() }
    };
    let said = |lock_settings| {
        vec![
            reading(RESOLVE, "\"No activity found\""),
            reading(USER, "\"Started users state: [0=RUNNING_LOCKED]\""),
            reading(BOOTED, "\"1\""),
            reading(LOCK_SETTINGS, lock_settings),
        ]
    };
    assert_eq!(
        locked_with("echo '    CredentialType: PIN'").await,
        Launcher::UserLocked
    );
    assert_eq!(
        locked_with("echo '    CredentialType: NONE'").await,
        Launcher::NotStarted(said("\"CredentialType: NONE\""))
    );
    assert_eq!(
        locked_with("echo 'User State:'").await,
        Launcher::LockUnread(said("\"User State:\""))
    );
}

#[tokio::test]
async fn a_package_the_manager_described_with_a_table_and_no_launcher_has_none() {
    let dump = "echo 'Activity Resolver Table:'; echo '  Non-Data Actions:'; \
                echo '      android.intent.action.VIEW:'; \
                echo '        5aa0011 example.app/.Links filter 1100aa0'; echo; \
                echo 'Packages:'; echo '  Package [example.app] (fb0956):'";
    let result = lookup(&[(RESOLVE, NO_ACTIVITY), (USER, UNLOCKED), (PACKAGE, dump)]).await;
    assert_eq!(
        result.unwrap(),
        Launcher::Missing(vec![
            reading(RESOLVE, "exit 0 with \"No activity found\""),
            reading(
                USER,
                "exit 0 with \"Started users state: [0=RUNNING_UNLOCKED]\""
            ),
            reading(
                PACKAGE,
                "exit 0 with 7 lines on stdout, among them \"Package [example.app] (fb0956):\"; \
                 its \"Activity Resolver Table:\" section, 3 lines: \"Non-Data Actions:\" / \
                 \"android.intent.action.VIEW:\" / \"5aa0011 example.app/.Links filter 1100aa0\"; \
                 on stderr nothing"
            ),
        ])
    );
}

/// The verdict on a package described without the table, on a device whose
/// `pm list packages` runs `list`, and what that query answered.
async fn described_without_a_table(list: &str) -> (Launcher, String) {
    let found = lookup(&[
        (RESOLVE, NO_ACTIVITY),
        (USER, UNLOCKED),
        (PACKAGE, DESCRIBED_WITHOUT_A_TABLE),
        (LISTED, list),
    ])
    .await
    .unwrap();
    let readings = match &found {
        Launcher::TableAbsent(r) | Launcher::NotInstalled(r) => r.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        readings[..3],
        [
            reading(RESOLVE, "exit 0 with \"No activity found\""),
            reading(
                USER,
                "exit 0 with \"Started users state: [0=RUNNING_UNLOCKED]\""
            ),
            reading(
                PACKAGE,
                "exit 0 with 3 lines on stdout, among them \"Package [example.app] (fb0956):\"; \
                 no \"Activity Resolver Table:\" section; on stderr nothing"
            ),
        ]
    );
    assert_eq!((readings.len(), readings[3].query.as_str()), (4, LISTED));
    (found, readings[3].answer.clone())
}

/// A dump cut short describes the package without the table, as one with
/// no activities may: neither says the app has no launcher, and a list that
/// was not read does not say it is gone.
#[tokio::test]
async fn a_package_described_without_an_activity_table_is_not_said_to_have_no_launcher() {
    let rows = [
        (
            "echo package:android; echo package:example.app",
            "exit 0 with 2 packages, \"example.app\" among them",
        ),
        ("true", "exit 0 with nothing"),
        (
            "echo package:example.apple",
            "exit 0 with \"package:example.apple\"",
        ),
        (
            "echo \"cmd: Can't find service: package\" >&2; exit 20",
            "exit 20 with \"cmd: Can't find service: package\"",
        ),
    ];
    let mut judged = 0;
    for (list, said) in rows {
        let (found, answer) = described_without_a_table(list).await;
        assert!(
            matches!(found, Launcher::TableAbsent(_)),
            "{list}: {found:?}"
        );
        assert_eq!(answer, said);
        judged += 1;
    }
    assert_eq!(judged, 4);
}

/// Measured 2026-12-25 on Android 16: a package lost in a restart was still
/// described, without the table, and was in no list of packages.
#[tokio::test]
async fn a_package_described_and_not_listed_is_not_installed() {
    let (found, answer) =
        described_without_a_table("echo package:android; echo package:example.apple").await;
    assert!(matches!(found, Launcher::NotInstalled(_)), "{found:?}");
    assert_eq!(
        answer,
        "exit 0 with 2 packages, \"example.app\" not among them"
    );
}

#[tokio::test]
async fn a_package_the_manager_does_not_have_is_not_installed() {
    let result = lookup(&[
        (RESOLVE, NO_ACTIVITY),
        (USER, UNLOCKED),
        (PACKAGE, "echo 'Unable to find package: example.app'"),
    ])
    .await;
    assert_eq!(
        result.unwrap(),
        Launcher::NotInstalled(vec![
            reading(RESOLVE, "exit 0 with \"No activity found\""),
            reading(
                USER,
                "exit 0 with \"Started users state: [0=RUNNING_UNLOCKED]\""
            ),
            reading(
                PACKAGE,
                "exit 0 with 1 line on stdout, among them \"Unable to find package: example.app\"; \
                 no \"Activity Resolver Table:\" section; on stderr nothing"
            ),
        ])
    );
}

#[test]
fn the_readings_are_said_as_which_query_got_which_answer() {
    let said = Reading::said(&[reading(USER, "nothing"), reading(PACKAGE, "\"x\"")]);
    assert_eq!(
        said,
        "`dumpsys user` answered nothing; `dumpsys package example.app` answered \"x\""
    );
}
