//! A condition on a name that was never set is not met, and `smix run` says
//! the name and where it stands once on stderr and once in the `warnings` of
//! `--json`; a name `||` gives a default for is said nowhere.

use super::a_chain_hit_is_said_the_same_everywhere::{
    ios_runner, landed, run, said, screen, stderr,
};
use super::a_device_change_is_read_back::Host;
use serde_json::json;

fn flow(condition: &str) -> String {
    format!(
        "appId: jp.example.app\n---\n- tapOn: {{ id: ok }}\n- runFlow:\n    when:\n      true: {condition}\n    commands:\n      - tapOn: {{ id: ok }}\n"
    )
}

#[test]
fn a_skip_on_a_name_never_set_says_the_name_on_stderr_and_in_the_result() {
    let mut walked = 0;
    for (condition, name) in [
        ("${output.skipOnboarding == 'yes'}", "output.skipOnboarding"),
        ("${SKIP_ONBOARDING == 'yes'}", "SKIP_ONBOARDING"),
    ] {
        let host = Host::new("never-set-skips");
        let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
        let out = run(&host, &flow(condition), port, &[]);
        let err = stderr(&out);
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert_eq!(err.matches("SKIPPED: ").count(), 1, "{err}");
        let note =
            format!("step 2, runFlow.when.true: `{name}` was never set, so it reads as undefined");
        assert_eq!(err.matches(&format!("WARN: {note}")).count(), 1, "{err}");
        let said = said(&out);
        assert_eq!(said["ok"], true, "{said}");
        assert_eq!(said["skipped"], 1, "{said}");
        assert_eq!(said["warnings"], json!([note]), "{said}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_default_runs_the_block_and_says_nothing() {
    let host = Host::new("never-set-default");
    let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
    let out = run(&host, &flow("${SKIP_ONBOARDING || 'yes'}"), port, &[]);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(err.matches("never set").count(), 0, "{err}");
    let said = said(&out);
    assert_eq!(said["skipped"], 0, "{said}");
    assert_eq!(said["warnings"], json!([]), "{said}");
}
