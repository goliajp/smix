//! Every place a failed Android `runner up` first builds its sentence,
//! with whose failure it is and what drives it. A place driven through the
//! binary is named exactly as its row; a place reached only after the
//! screen's settle has waited out its whole limit is read in process on a
//! clock that does not move by itself, named exactly as a row there; the
//! others are judged by the unit test that hands the judgement the error
//! value the place builds, and are driven nowhere because they need a
//! device, a race or a machine without a home.

/// The places not driven through the binary are judged, with the error
/// value each builds, by
/// `cmd::runner::whose_android::tests::every_failed_android_bring_up_is_judged`.
const UNIT: &str = "unit";
/// A row of the first file, of `_started`, of `_answering`, of `_app`, of
/// `_held` or of `_unrecorded` drives it.
const DRIVEN: &str = "driven";
/// A row of `runner_android::tests::said_in_process` in smix-capsule reads
/// its whole sentence and how long the settle before it took; whose
/// failure it is, from the error value, is judged with the unit places.
const PROCESS: &str = "process";

/// The places the in-process rows name, read from their table.
fn read_in_process() -> Vec<String> {
    let table = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../smix-capsule/src/runner_android/tests/said_in_process.rs");
    let text = std::fs::read_to_string(&table).expect("the in-process table");
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("origin: \""))
        .map(|l| l.trim_end_matches("\",").to_string())
        .collect()
}

/// (place, cause, how it is tested), one per line of [`ORIGINS`].
fn origins() -> Vec<(&'static str, &'static str, &'static str)> {
    ORIGINS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let mut parts = l.split(" | ");
            let mut next = || parts.next().unwrap_or_else(|| panic!("three parts: {l}"));
            (next(), next(), next())
        })
        .collect()
}

/// One place per line: `place | cause | how it is tested`; a line that
/// starts with `#` names the step the places below it belong to.
const ORIGINS: &str = "\
# up_with_options, before anything is installed
smix-adb binary.rs:check_starts | host | driven
smix-adb binary.rs:did_not_start | host | unit
smix-capsule runner_android.rs:device_present (list not read) | host | unit
smix-capsule runner_android/up.rs:up_with_options (not listed, unregistered) | flow | driven
smix-capsule runner_android/up.rs:up_with_options (not listed, registered) | device | driven
smix-capsule device_fence.rs:check (NoLedgerHome) | host | unit
smix-capsule device_fence.rs:refused (LedgerUnread) | host | driven
smix-capsule device_fence.rs:refused (Unanswered) | flow | driven
smix-capsule runner.rs:machine_leases (up_with_options) | host | unit
smix-capsule holder_gate.rs:android_gate (Foreign) | host | driven
smix-capsule holder_gate.rs:android_gate (Unreadable) | host | unit
# which APK: the checkout's, rebuilt, or the machine's
smix-capsule test_apk.rs:find_test_apk (not marked) | host | unit
smix-capsule runner_android/apk.rs:ensure_installed_apk (no machine directory) | host | unit
smix-capsule runner_android/apk.rs:ensure_installed_apk (sources not extracted) | host | unit
smix-capsule runner_android/apk.rs:ensure_built (lock not opened) | host | unit
smix-capsule runner_android/apk.rs:ensure_built (lock not waited for) | host | unit
smix-capsule runner_android/apk.rs:no_sdk | host | driven
smix-capsule runner_android/apk.rs:build_apk_in (not started) | host | driven
smix-capsule runner_android/apk.rs:build_apk_in (failed) | unknown | driven
smix-capsule runner_android/apk.rs:build_apk_in (no APK) | host | driven
# the named app, put in front (a runner already answering, or one just started)
smix-capsule android_bring_back.rs:start_app (installed, adb not run) | host | unit
smix-capsule android_bring_back.rs:start_app (installed, adb exited) | unknown | driven
smix-capsule android_bring_back.rs:start_app (not installed) | flow | driven
smix-capsule android_bring_back.rs:start_app (launcher lookup, adb not run) | host | unit
smix-capsule android_bring_back.rs:start_app (launcher lookup, adb exited) | unknown | driven
smix-capsule android_bring_back.rs:start_app (user locked) | device | driven
smix-capsule android_bring_back.rs:start_app (lock unread) | device | driven
smix-capsule android_bring_back.rs:start_app (no launcher activity) | app | driven
smix-capsule android_bring_back.rs:start_app (no activity table) | unknown | driven
smix-capsule android_bring_back.rs:start_app (uninstalled after the check) | flow | driven
smix-capsule android_bring_back.rs:start_app (device starting) | device | driven
smix-capsule android_bring_back.rs:start_app (force-stop, adb not run) | host | unit
smix-capsule android_bring_back.rs:start_app (force-stop, adb exited) | unknown | driven
smix-capsule android_bring_back.rs:start_app (window still listed) | smix | process
smix-adb launch.rs:start_launcher_activity (adb not run) | host | unit
smix-adb launch.rs:start_launcher_activity (am start refused) | unknown | driven
smix-capsule android_bring_back.rs:settle (another app in front) | app | unit
smix-capsule android_bring_back.rs:await_in_front | app | process
# a runner already answering
smix-capsule runner_android/up.rs:judge_running_runner (covered) | device | process
smix-capsule android_screen_state.rs:unsettled_refusal (locked) | device | process
smix-capsule android_screen_state.rs:unsettled_refusal (read unlocked) | unknown | process
smix-capsule android_screen_state.rs:unsettled_refusal (not known locked) | unknown | unit
smix-capsule runner_android.rs:runner_view_is_current (no windows) | smix | unit
smix-capsule runner_android.rs:runner_view_is_current (another app) | smix | driven
smix-capsule runner_android/up.rs:up_with_options (replaced runner, adb not run) | host | unit
smix-capsule runner_android/up.rs:up_with_options (replaced runner, adb exited) | unknown | driven
# install and forward
smix-adb packages.rs:install_test_apk (adb not run) | host | unit
smix-adb packages.rs:install_test_apk (adb exited) | unknown | driven
smix-adb forwarding.rs:install (adb not run) | host | unit
smix-adb forwarding.rs:install (adb exited) | unknown | driven
# the instrumentation, each said with what was taken back
smix-capsule runner_android/up.rs:spawn_instrumentation (log directory) | host | driven
smix-capsule runner_android/up.rs:spawn_instrumentation (log file) | host | unit
smix-capsule runner_android/up.rs:spawn_instrumentation (log handle) | host | unit
smix-capsule runner_android/up.rs:spawn_instrumentation (adb not run) | host | unit
smix-capsule runner.rs:machine_leases (record_or_abandon) | host | unit
smix-capsule runner_android/instrumentation.rs:record_or_abandon (exited, not attached) | device | driven
smix-capsule runner_android/instrumentation.rs:record_or_abandon (ledger not written) | host | driven
smix-capsule runner_android/instrumentation.rs:record_or_abandon (process table unread) | host | unit
smix-capsule runner_android/instrumentation.rs:record_or_abandon (exited, log unread) | unknown | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (ended, another client) | host | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (ended, not attached) | device | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (ended, no cause named) | unknown | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (ended, log unread) | unknown | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (timed out) | unknown | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, log unread) | unknown | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, another client) | host | driven
smix-capsule runner_android/unfinished.rs:wait_for_health (timed out, not attached) | device | driven
# the runner answered and its automation sees no app
smix-capsule android_screen_state.rs:no_app_refusal (system UI not running) | device | unit
smix-capsule android_screen_state.rs:no_app_refusal (not responding) | device | unit
smix-capsule android_screen_state.rs:no_app_refusal (display off) | device | process
smix-capsule android_screen_state.rs:no_app_refusal (locked) | device | process
smix-capsule android_screen_state.rs:no_app_refusal (covered) | device | unit
smix-capsule android_screen_state.rs:no_app_refusal (awake and unlocked) | smix | process
smix-capsule android_screen_state.rs:no_app_refusal (screen not read) | unknown | unit
# what a bring-up that started something took back, said after the failure
smix-capsule runner_android/unfinished.rs:take_back | the failure it follows | unit
";

#[test]
fn every_place_a_failed_android_runner_up_is_built_is_listed_and_each_driven_one_has_its_row() {
    let rows: Vec<(&str, &str)> = super::a_failed_android_runner_up_says_whose_it_is::origins()
        .into_iter()
        .chain(super::a_failed_android_runner_up_says_whose_it_is_started::origins())
        .chain(super::a_failed_android_runner_up_says_whose_it_is_answering::origins())
        .chain(super::a_failed_android_runner_up_says_whose_it_is_app::origins())
        .chain(super::a_failed_android_runner_up_says_whose_it_is_held::origins())
        .chain(super::a_failed_android_runner_up_says_whose_it_is_unrecorded::origins())
        .collect();
    let origins = origins();
    let driven: Vec<(&str, &str)> = origins
        .iter()
        .filter(|(_, _, how)| *how == DRIVEN)
        .map(|(place, cause, _)| (*place, *cause))
        .collect();
    let mut listed = driven.clone();
    listed.sort_unstable();
    let mut sorted_rows = rows.clone();
    sorted_rows.sort_unstable();
    assert_eq!(
        listed, sorted_rows,
        "the driven places, or their causes, and the rows differ"
    );
    assert_eq!(driven.len(), 37);
    let mut in_process: Vec<&str> = origins
        .iter()
        .filter(|(_, _, how)| *how == PROCESS)
        .map(|(place, _, _)| *place)
        .collect();
    in_process.sort_unstable();
    let mut table = read_in_process();
    table.sort_unstable();
    assert_eq!(
        in_process, table,
        "the places read in process and the rows of their table differ"
    );
    assert_eq!(in_process.len(), 8);
    let judged_elsewhere = origins.iter().filter(|(_, _, how)| *how == UNIT).count();
    assert_eq!(judged_elsewhere, 30);
    assert_eq!(
        judged_elsewhere + driven.len() + in_process.len(),
        origins.len()
    );
    assert_eq!(origins.len(), 75);
}
