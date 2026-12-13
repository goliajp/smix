use super::a_device_change_is_read_back::{APP, Host, listed};
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::EMULATOR;

fn check_uninstall_failure(reply: &str, diagnostic: &str) {
    let uninstall = format!("-s {EMULATOR} uninstall {APP}");
    let host = Host::with_adb(
        "uninstall-failure",
        &format!("{}\n'{uninstall}') {reply}; exit 255;;", listed()),
    );
    let out = host.run(&["sim", "uninstall", "--device", EMULATOR, "--app", APP]);
    assert!(
        out.status.code().is_some_and(|code| code != 0),
        "{}",
        text(&out)
    );
    let asked = host.asked();
    assert_eq!(
        asked.iter().filter(|call| *call == &uninstall).count(),
        1,
        "{asked:?}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&format!("adb {uninstall} exited 255 (0ms): {diagnostic}\n")),
        "{}",
        text(&out)
    );
}

#[test]
fn an_uninstall_with_only_stdout_reports_it() {
    check_uninstall_failure(
        "echo 'Failure [DELETE_FAILED_INTERNAL_ERROR]'",
        "Failure [DELETE_FAILED_INTERNAL_ERROR]",
    );
}

#[test]
fn an_uninstall_with_only_stderr_keeps_its_diagnostic() {
    check_uninstall_failure("echo 'error: device offline' >&2", "error: device offline");
}

#[test]
fn an_uninstall_with_both_streams_reports_both() {
    check_uninstall_failure(
        "echo 'Failure [DELETE_FAILED_INTERNAL_ERROR]'; echo 'error: transport reset' >&2",
        "error: transport reset\nstdout: Failure [DELETE_FAILED_INTERNAL_ERROR]",
    );
}
