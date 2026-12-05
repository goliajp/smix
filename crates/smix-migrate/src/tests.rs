
use super::*;

#[test]
fn rename_tap_on_to_tap() {
    let yaml = "appId: com.example\n---\n- tapOn: Login\n- tapOn:\n    text: Submit\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("tap: Login"));
    assert!(out.contains("tap:"));
    assert!(!out.contains("tapOn:"));
    assert_eq!(report.step_count, 2);
    assert_eq!(report.renamed.len(), 2);
}

#[test]
fn rename_extended_wait_until() {
    let yaml =
        "appId: com.example\n---\n- extendedWaitUntil:\n    visible: Ready\n    timeout: 3000\n";
    let (out, _) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("expect:"));
    assert!(out.contains("timeoutMs: 3000"));
    assert!(!out.contains("extendedWaitUntil"));
    assert!(!out.contains("timeout: 3000"));
}

#[test]
fn rename_retry_max() {
    let yaml = "appId: com.example\n---\n- retry:\n    max: 3\n    commands:\n    - tapOn: X\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("maxRetries: 3"));
    assert!(!out.contains("max: 3"));
    assert!(out.contains("tap: X"));
    assert_eq!(report.step_count, 2);
}

#[test]
fn strip_launchapp_clearstate_false() {
    let yaml = "appId: com.example\n---\n- launchApp:\n    clearState: false\n    permissions:\n      camera: allow\n";
    let (out, _) = Migrator::default().migrate(yaml).unwrap();
    assert!(!out.contains("clearState: false"));
    assert!(out.contains("permissions:"));
}

#[test]
fn unknown_verb_reported_and_preserved() {
    let yaml = "appId: com.example\n---\n- runScript:\n    script: foo.js\n- tapOn: X\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("runScript:"));
    assert!(out.contains("tap: X"));
    assert_eq!(report.unknown_verbs, vec!["runScript"]);
}

/// The count is the flow's, so a step the codemod had no rule for still
/// counts. It used to be incremented inside the rule branch, which made
/// an already-migrated file report zero steps while rewriting it.
#[test]
fn step_count_counts_steps_the_codemod_had_nothing_to_do_with() {
    let yaml = "appId: com.example\n---\n- tap: Already\n- swipe: up\n";
    let (_, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(report.renamed.is_empty(), "nothing to rename here");
    assert_eq!(report.step_count, 2);
}

#[test]
fn things_that_are_not_verbs_are_reported_rather_than_passed_through() {
    // These were in VERB_TABLE, so this asserted the codemod carried them
    // through in silence. Neither is a verb: `ocrText` is a selector
    // field (`tapOn: {ocrText: "Sign In"}`) and `tapById` is written
    // `tapOn: {id: submit}`. The parser rejects both, so passing them
    // through quietly hands the author yaml that will not run.
    let yaml = "appId: com.example\n---\n- ocrText: Sign In\n- tapById: submit\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(
        out.contains("ocrText: Sign In"),
        "unknown verbs stay verbatim"
    );
    assert!(out.contains("tapById: submit"));
    assert_eq!(report.unknown_verbs, vec!["ocrText", "tapById"]);
    assert!(report.renamed.is_empty());
}

#[test]
fn nested_runflow_inline_walked() {
    let yaml = "appId: com.example\n---\n- runFlow:\n    when:\n      visible: Splash\n    commands:\n    - tapOn: Skip\n    - inputText: hello\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("tap: Skip"));
    assert!(out.contains("fill: hello"));
    // runFlow stays runFlow — only inner steps rename.
    assert!(out.contains("runFlow:"));
    assert!(report.renamed.iter().any(|r| r.to == "tap"));
    assert!(report.renamed.iter().any(|r| r.to == "fill"));
}

#[test]
fn stop_app_becomes_terminate() {
    let yaml = "appId: com.example\n---\n- stopApp: com.other\n";
    let (out, _) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("terminate: com.other"));
    assert!(!out.contains("stopApp"));
}

#[test]
fn multi_doc_yaml_preserves_split() {
    let yaml = "appId: com.example\n---\n- tapOn: A\n";
    let (out, _) = Migrator::default().migrate(yaml).unwrap();
    // Two docs → separator preserved
    assert!(out.contains("---"));
    assert!(out.contains("tap: A"));
}

#[test]
fn parse_error_surfaces() {
    let yaml = "appId: com.example\n---\n- [unclosed\n";
    let err = Migrator::default().migrate(yaml).unwrap_err();
    matches!(err, MigrateError::Parse(_));
}

#[test]
fn empty_flow_no_ops() {
    let yaml = "appId: com.example\n---\n";
    let (out, report) = Migrator::default().migrate(yaml).unwrap();
    assert!(out.contains("appId: com.example"));
    assert_eq!(report.step_count, 0);
}
