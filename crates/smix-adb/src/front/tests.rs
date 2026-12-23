use super::*;
use smix_runner_wire::Window;

const APP: &str = "dev.smix.fixture";
const LAUNCHER: &str = "com.android.launcher3";
const PERMISSION: &str = "com.google.android.permissioncontroller";
const SETTINGS: &str = "com.android.settings";

const HEAD: &str = "ACTIVITY MANAGER ACTIVITIES (dumpsys activity activities)\n\
                    Display #0 (activities from top to bottom):\n";

/// The fixture in front, in the shape `dumpsys activity activities`
/// prints on API 36.
fn app_in_front() -> String {
    format!(
        "{HEAD}  * Task{{6b5e1c2 #23 type=standard A=10187:{APP} U=0 visible=true \
         visibleRequested=true mode=fullscreen translucent=false sz=1}}\n\
         \x20   topResumedActivity=ActivityRecord{{103373449 u0 {APP}/.MainActivity t23}}\n\
         \x20   * Hist  #0: ActivityRecord{{103373449 u0 {APP}/.MainActivity t23}}\n\
         \x20 * Task{{2c41a7 #1 type=home U=0 visible=false visibleRequested=false \
         mode=fullscreen translucent=false sz=1}}\n\
         \x20   * Task{{9e0d3f5 #20 type=home A=10141:{LAUNCHER} U=0 visible=false sz=1}}\n\
         \x20     * Hist  #0: ActivityRecord{{58210373 u0 {LAUNCHER}/.uioverrides.QuickstepLauncher t20}}\n\
         \n\
         \x20 Resumed activities in task display areas (from top to bottom):\n\
         \x20   Resumed: ActivityRecord{{103373449 u0 {APP}/.MainActivity t23}}\n\
         \n\
         \x20 ResumedActivity: ActivityRecord{{103373449 u0 {APP}/.MainActivity t23}}\n"
    )
}

/// A dump whose display-level line is `resumed`, the rest as above.
fn with_resumed(resumed: &str) -> String {
    let front = app_in_front();
    let (head, _) = front
        .rsplit_once("  ResumedActivity:")
        .expect("the line to replace");
    format!("{head}{resumed}\n")
}

/// The permission dialog over the fixture, as API 36 printed it: the
/// permission controller's activity resumed in the fixture's own task, whose
/// root activity is the fixture's.
const PERMISSION_OVER_THE_APP: &str =
    include_str!("../../tests/fixtures/dumpsys-activities-permission-over-app-api36.txt");

/// Settings started over the fixture, as API 36 printed it: a task of its
/// own, whose affinity is `com.android.settings.root`.
const SETTINGS_OVER_THE_APP: &str =
    include_str!("../../tests/fixtures/dumpsys-activities-settings-over-app-api36.txt");

fn window(kind: u64, package: &str, readable: bool, focused: bool) -> Window {
    Window {
        kind,
        package: package.into(),
        readable,
        focused,
    }
}

fn listed(windows: Vec<Window>) -> WindowList {
    WindowList::Read(Windows { windows })
}

fn app_window_readable() -> WindowList {
    listed(vec![
        window(3, "com.android.systemui", true, false),
        window(1, APP, true, true),
    ])
}

fn shade_down() -> WindowList {
    listed(vec![
        window(3, "com.android.systemui", true, false),
        window(3, "com.android.systemui", true, true),
    ])
}

fn look(dump: String, windows: WindowList) -> Look {
    Look {
        dump: Ok(dump),
        windows,
    }
}

fn for_user_0() -> Asked<'static> {
    Asked {
        front: APP,
        user: Ok(Some(0)),
    }
}

fn judged(dump: String, windows: WindowList) -> Judged {
    judge(&look(dump, windows), &for_user_0())
}

fn unread_why(judged: Judged) -> String {
    match judged {
        Judged::Unread { why } => why,
        other => panic!("expected unread, got {other:?}"),
    }
}

#[test]
fn row_1_a_failed_read_is_unread_and_no_runner_is_not_one() {
    let dump_failed = Look {
        dump: Err("adb exited 1".into()),
        windows: app_window_readable(),
    };
    let why = unread_why(judge(&dump_failed, &for_user_0()));
    assert!(
        why.contains("dump was not read") && why.contains("adb exited 1"),
        "{why}"
    );
    let list_failed = look(
        app_in_front(),
        WindowList::Unread("the runner's window list was not read: it did not answer".into()),
    );
    let why = unread_why(judge(&list_failed, &for_user_0()));
    assert!(why.contains("window list was not read"), "{why}");
    assert_eq!(
        judged(app_in_front(), WindowList::NoRunner),
        Judged::InFront { over: None },
        "no runner is not a failed read"
    );
}

#[test]
fn row_2_no_line_a_malformed_line_and_an_empty_one_are_each_unread() {
    let no_line = unread_why(judged(
        format!("{HEAD}  mFocusedApp=null\n"),
        app_window_readable(),
    ));
    assert!(no_line.contains("no `ResumedActivity:` line"), "{no_line}");
    let malformed = unread_why(judged(
        with_resumed("  ResumedActivity: ActivityRecord{27c u0 / t1}"),
        app_window_readable(),
    ));
    assert!(malformed.contains("names no component"), "{malformed}");
    let empty = unread_why(judged(
        with_resumed("  ResumedActivity:"),
        app_window_readable(),
    ));
    assert_eq!(empty, malformed, "an empty line is not the platform's null");
    let empty_dump = unread_why(judged(String::new(), WindowList::NoRunner));
    assert!(empty_dump.contains("empty dump"), "{empty_dump}");
}

#[test]
fn row_3_two_resumed_lines_are_unread_and_say_how_many() {
    let two = format!(
        "{}  ResumedActivity: ActivityRecord{{91f u0 {SETTINGS}/.Settings t24}}\n",
        app_in_front()
    );
    let why = unread_why(judged(two, app_window_readable()));
    assert!(why.starts_with("2 resumed activities are listed"), "{why}");
}

#[test]
fn row_4_another_user_or_an_unread_one_is_unread() {
    let on_user_10 = with_resumed(&format!(
        "  ResumedActivity: ActivityRecord{{103373449 u10 {APP}/.MainActivity t23}}"
    ));
    let why = unread_why(judged(on_user_10, app_window_readable()));
    assert!(why.contains("user 10") && why.contains("user 0"), "{why}");
    let not_read = Asked {
        front: APP,
        user: Ok(None),
    };
    let why = unread_why(judge(
        &look(app_in_front(), app_window_readable()),
        &not_read,
    ));
    assert!(why.contains("was not read"), "{why}");
    let failed = Asked {
        front: APP,
        user: Err("adb: device offline"),
    };
    let why = unread_why(judge(&look(app_in_front(), app_window_readable()), &failed));
    assert!(why.contains("adb: device offline"), "{why}");
    let no_user = with_resumed(&format!(
        "  ResumedActivity: ActivityRecord{{103373449 {APP}/.MainActivity t23}}"
    ));
    let why = unread_why(judged(no_user, app_window_readable()));
    assert!(why.contains("names no user"), "{why}");
}

/// Users are compared only for a named activity: a launch whose user was
/// not read still reports the null it read.
#[test]
fn row_4_an_unread_user_does_not_hide_no_activity_resumed() {
    let not_read = Asked {
        front: APP,
        user: Ok(None),
    };
    let none = with_resumed("  ResumedActivity: null");
    let Judged::NoneResumed { read } = judge(&look(none, WindowList::NoRunner), &not_read) else {
        panic!("expected none resumed");
    };
    assert_eq!(read.json(), &json!({ "resumed": null }));
}

#[test]
fn row_5_the_app_resumed_with_its_window_readable_is_in_front() {
    assert_eq!(
        judged(app_in_front(), app_window_readable()),
        Judged::InFront { over: None }
    );
    assert_eq!(
        judged(app_in_front(), WindowList::NoRunner),
        Judged::InFront { over: None }
    );
}

#[test]
fn row_5_the_app_resumed_before_its_window_can_be_read_is_not_yet() {
    let launcher_only = listed(vec![
        window(3, "com.android.systemui", true, false),
        window(1, LAUNCHER, true, false),
        window(1, APP, false, false),
    ]);
    let Judged::NotYet { why } = judged(app_in_front(), launcher_only) else {
        panic!("expected not yet");
    };
    assert!(why.contains(APP) && why.contains(LAUNCHER), "{why}");
}

#[test]
fn the_owner_of_a_task_is_the_package_of_its_root_activity() {
    assert_eq!(
        owner_of_task(PERMISSION_OVER_THE_APP, Some(570)),
        TaskOwner::Of(APP.into())
    );
    assert_eq!(
        owner_of_task(SETTINGS_OVER_THE_APP, Some(571)),
        TaskOwner::Of(SETTINGS.into()),
        "the affinity com.android.settings.root is not the owner"
    );
    assert_eq!(
        owner_of_task(SETTINGS_OVER_THE_APP, Some(570)),
        TaskOwner::Of(APP.into())
    );
}

#[test]
fn a_task_the_dump_does_not_root_is_not_told() {
    assert_eq!(
        owner_of_task(PERMISSION_OVER_THE_APP, Some(999)),
        TaskOwner::NotTold,
        "task absent"
    );
    assert_eq!(
        owner_of_task(PERMISSION_OVER_THE_APP, None),
        TaskOwner::NotTold
    );
    let no_root = PERMISSION_OVER_THE_APP.replace("rootOfTask=true", "rootOfTask=false");
    assert_eq!(owner_of_task(&no_root, Some(570)), TaskOwner::NotTold);
    let no_package = PERMISSION_OVER_THE_APP.replace(
        "packageName=dev.smix.fixture",
        "processName=dev.smix.fixture",
    );
    assert_eq!(owner_of_task(&no_package, Some(570)), TaskOwner::NotTold);
    let other_shape = PERMISSION_OVER_THE_APP.replace(
        "rootOfTask=true task=Task{64c8ad4 #570 ",
        "rootOfTask=true task=#570 ",
    );
    assert_eq!(owner_of_task(&other_shape, Some(570)), TaskOwner::NotTold);
    assert_eq!(owner_of_task(&app_in_front(), Some(23)), TaskOwner::NotTold);
}

#[test]
fn two_roots_of_one_task_naming_different_packages_are_not_told() {
    let two = format!(
        "{PERMISSION_OVER_THE_APP}\n\
         \x20   * Hist  #0: ActivityRecord{{91f u0 {SETTINGS}/.Settings t570}}\n\
         \x20     packageName={SETTINGS} processName={SETTINGS}\n\
         \x20     rootOfTask=true task=Task{{8c03 #570 type=standard A=1000:{SETTINGS}}}\n"
    );
    assert_eq!(owner_of_task(&two, Some(570)), TaskOwner::NotTold);
}

#[test]
fn row_6_a_permission_dialog_in_the_apps_task_is_the_app_in_front_under_it() {
    let windows = listed(vec![
        window(1, PERMISSION, true, true),
        window(1, APP, true, false),
    ]);
    for windows in [WindowList::NoRunner, windows] {
        assert_eq!(
            judged(PERMISSION_OVER_THE_APP.into(), windows),
            Judged::InFront {
                over: Some(PERMISSION.into())
            }
        );
    }
}

#[test]
fn row_7_another_package_whose_task_is_not_told_is_unread() {
    let launcher = with_resumed(&format!(
        "  ResumedActivity: ActivityRecord{{58210373 u0 {LAUNCHER}/.uioverrides.QuickstepLauncher t20}}"
    ));
    let windows = listed(vec![window(1, LAUNCHER, true, true)]);
    let Judged::OwnerNotTold { package, why } = judged(launcher, windows) else {
        panic!("expected the owner not told");
    };
    assert_eq!(package, LAUNCHER);
    assert!(why.contains("whether it runs in a task of"), "{why}");
}

#[test]
fn row_8_another_apps_task_is_elsewhere() {
    let windows = listed(vec![window(1, SETTINGS, true, true)]);
    let Judged::Elsewhere { package, read } = judged(SETTINGS_OVER_THE_APP.into(), windows) else {
        panic!("expected elsewhere");
    };
    assert_eq!(package, SETTINGS);
    assert_eq!(read.json(), &json!({ "resumed": SETTINGS }));
}

#[test]
fn row_9_no_activity_resumed_reports_the_null_it_read() {
    let none = with_resumed("  ResumedActivity: null");
    let Judged::NoneResumed { read } = judged(none, WindowList::NoRunner) else {
        panic!("expected none resumed");
    };
    assert_eq!(read.json(), &json!({ "resumed": null }));
}

#[test]
fn row_10_system_ui_holding_the_focus_is_looked_at_again() {
    let Judged::SystemUi { why } = judged(app_in_front(), shade_down()) else {
        panic!("expected system UI in front");
    };
    assert!(why.contains("system UI holds the focus"), "{why}");
}

#[test]
fn rows_9_and_10_on_one_look_are_row_10() {
    let none = with_resumed("  ResumedActivity: null");
    assert!(matches!(
        judged(none.clone(), shade_down()),
        Judged::SystemUi { .. }
    ));
    assert!(
        matches!(
            judged(
                none,
                listed(vec![window(3, "com.android.systemui", true, false)])
            ),
            Judged::NoneResumed { .. }
        ),
        "without the focus, system UI is not in front"
    );
}
