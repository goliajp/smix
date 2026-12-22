//! A condition on a name that was never set is not met, and `smix run` says
//! the name and where it stands once on stderr and once in the `warnings` of
//! `--json`, whether the run passes or fails; a name `||` gives a default for
//! is said nowhere.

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

/// The step that fails is often one the skipped block should have made ready.
#[test]
fn a_run_that_fails_later_carries_the_note_too() {
    let note = |step: usize| {
        format!(
            "step {step}, runFlow.when.true: `output.skipOnboarding` was never set, so it reads as undefined"
        )
    };
    let gated = flow("${output.skipOnboarding == 'yes'}");
    let missing = "- assertVisible: { id: gone }\n";
    let host = Host::new("never-set-fails");
    std::fs::write(host.at("sub.yaml"), format!("{gated}{missing}")).expect("a subflow");
    let in_a_subflow = "appId: jp.example.app\n---\n- runFlow: sub.yaml\n".to_string();
    let mut walked = 0;
    for (flow, step) in [(format!("{gated}{missing}"), 2), (in_a_subflow, 2)] {
        let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
        let written = host.at("written");
        let out = run(&host, &flow, port, &["--debug-output", &written]);
        let err = stderr(&out);
        assert_eq!(out.status.code(), Some(3), "{err}");
        let said = said(&out);
        assert_eq!(said["ok"], false, "{said}");
        assert!(said["failure"].is_object(), "{said}");
        assert_eq!(said["warnings"], json!([note(step)]), "{said}\n{err}");
        let summary = std::fs::read(format!("{written}/run-summary.json")).expect("a summary");
        let summary: serde_json::Value = serde_json::from_slice(&summary).expect("json");
        assert_eq!(summary["runOutcome"], "failure", "{summary}");
        assert_eq!(summary["warnings"], said["warnings"], "{summary}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[test]
fn a_run_stopped_before_its_first_step_has_an_empty_list() {
    let host = Host::new("never-set-unstarted");
    let out = run(&host, "appId: a\n---\n- noSuchVerb: 1\n", 1, &[]);
    let said = said(&out);
    assert_eq!(said["runOutcome"], "failure", "{said}");
    assert_eq!(said["warnings"], json!([]), "{said}");
}
