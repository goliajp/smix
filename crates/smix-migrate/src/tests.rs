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

fn report_of(yaml: &str) -> MigrateReport {
    Migrator::default().migrate(yaml).expect("migrates").1
}

fn refused<'a>(report: &'a MigrateReport, place: &str, key: &str) -> Option<&'a RefusedKey> {
    report
        .refused_keys
        .iter()
        .find(|r| r.place == place && r.key == key)
}

/// Every key the parser refuses by name on a verb comes back with the
/// parser's own sentence, read from the same rows the parser reads.
#[test]
fn a_key_the_parser_refuses_by_name_is_reported_with_its_sentence() {
    let mut cells = 0;
    for row in smix_verbs::VERB_KEYS {
        for (key, why) in row.refusals() {
            let yaml = format!("appId: com.example\n---\n- {}:\n    {key}: 1\n", row.verb);
            let report = report_of(&yaml);
            let got = refused(&report, row.verb, key)
                .unwrap_or_else(|| panic!("{}.{key} is not reported: {report:?}", row.verb));
            assert_eq!(got.why, why, "{}.{key}", row.verb);
            assert!(
                report.unknown_selector_keys.iter().any(|k| k == key),
                "{}.{key}: {report:?}",
                row.verb
            );
            cells += 1;
        }
    }
    assert!(cells > smix_verbs::VERB_KEYS.len(), "walked {cells} cells");
}

#[test]
fn a_maestro_selector_key_is_reported_wherever_the_selector_sits() {
    let mut walked = 0;
    for key in [
        "retryTapIfNoChange",
        "waitToSettleTimeoutMs",
        "childOf",
        "containsChild",
        "containsDescendants",
        "traits",
        "width",
        "height",
        "tolerance",
        "css",
    ] {
        let why = smix_verbs::SELECTOR_REFUSED
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap_or_else(|| panic!("{key} is not refused by name"))
            .1;
        let top = report_of(&format!(
            "appId: com.example\n---\n- tap:\n    id: a\n    {key}: 1\n"
        ));
        assert_eq!(refused(&top, "tap", key).map(|r| r.why), Some(why), "{key}");
        let nested = report_of(&format!(
            "appId: com.example\n---\n- extendedWaitUntil:\n    visible:\n      id: a\n      below: {{ text: b, {key}: 1 }}\n    timeout: 5\n"
        ));
        assert_eq!(
            refused(&nested, "selector", key).map(|r| r.why),
            Some(why),
            "{key}: {nested:?}"
        );
        walked += 1;
    }
    assert_eq!(walked, 10);
}

#[test]
fn a_header_key_the_parser_refuses_is_reported_with_its_sentence() {
    let mut walked = 0;
    for (key, why) in smix_verbs::HEADER_REFUSED {
        let report = report_of(&format!("appId: com.example\n{key}: x\n---\n- tapOn: A\n"));
        assert_eq!(
            refused(&report, "header", key).map(|r| r.why),
            Some(*why),
            "{key}: {report:?}"
        );
        walked += 1;
    }
    assert_eq!(walked, 7);
}

#[test]
fn a_key_nobody_knows_is_reported_and_a_key_the_verb_reads_is_not() {
    let report = report_of(
        "appId: com.example\n---\n- launchApp:\n    clearState: true\n    zzNotAKey: 1\n- repeat:\n    times: 2\n    commands:\n      - scrollUntilVisible:\n          element: { id: row }\n          speeed: 40\n",
    );
    assert_eq!(report.unknown_selector_keys, vec!["zzNotAKey", "speeed"]);
    assert!(report.refused_keys.is_empty(), "{report:?}");
}

#[test]
fn a_key_that_is_data_is_not_reported() {
    let report = report_of(
        "appId: com.example\n---\n- setPermissions:\n    camera: allow\n- launchApp:\n    permissions: { notifications: deny }\n    arguments: { -flag: 1 }\n- tapOn:\n    localizedText: { en: OK, ja: はい }\n",
    );
    assert!(report.unknown_selector_keys.is_empty(), "{report:?}");
    assert!(report.refused_keys.is_empty(), "{report:?}");
}

/// A verb with no mapping form has no keys to hold a mapping to, and the
/// parser still refuses maestro's per-step keys on it by name.
#[test]
fn a_per_step_key_on_a_verb_that_takes_no_mapping_is_reported() {
    let mut missing = Vec::new();
    let mut cells = 0;
    for row in smix_verbs::VERB_KEYS {
        if !matches!(row.keys, smix_verbs::Keys::None) {
            continue;
        }
        for (key, why) in smix_verbs::STEP_REFUSED {
            let yaml = format!(
                "appId: com.example\n---\n- {}:\n    {key}: true\n",
                row.verb
            );
            let report = report_of(&yaml);
            if refused(&report, row.verb, key).map(|r| r.why) != Some(*why) {
                missing.push(format!("{}.{key}", row.verb));
            }
            cells += 1;
        }
    }
    assert!(
        missing.is_empty(),
        "{} of {cells} not reported: {}",
        missing.len(),
        missing.join(", ")
    );
    assert!(cells >= 30, "walked {cells} cells");
}

#[test]
fn a_key_of_a_nested_mapping_is_reported() {
    let report = report_of(
        "appId: com.example\n---\n- runFlow:\n    when:\n      visible: Splash\n      optional: true\n    commands:\n      - tapOn:\n          id: a\n          until:\n            visible: b\n            zzNotAKey: 1\n",
    );
    let optional = report.refused_keys.iter().find(|r| r.key == "optional");
    assert!(
        optional.is_some_and(|r| r.why.contains("toCondition")),
        "`when.optional` is not reported with its sentence: {report:?}"
    );
    assert!(
        report
            .unknown_selector_keys
            .iter()
            .any(|k| k == "zzNotAKey"),
        "a key `until` does not read is not reported: {report:?}"
    );
}
