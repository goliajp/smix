//! Every key of a flow file is read by the parser or refused by name.
//!
//! A key the parser walks past reads as written and does nothing: a
//! header's `env:` that sets no variable, `stopApp: { appId: other }` that
//! stops the flow's own app, `retryTapIfNoChange: true` that retries
//! nothing. The verbs are walked from the table the parser dispatches by,
//! so a verb added without its keys is a verb this file reaches.

use smix_adapter_maestro::{ParseError, parse_flow_yaml, set_ai_assertions_override};
use smix_verbs::{HEADER_KEYS, HEADER_REFUSED, Keys, VERB_KEYS, VERB_TABLE, VerbKeys};

const NOT_A_KEY: &str = "zzNotAKey";

/// The two verbs the parser dispatches and the verb table leaves out, so
/// that `smix migrate` flags them for review: smix has no JS runtime.
const SCRIPT_VERBS: [&str; 2] = ["runScript", "evalScript"];

fn parse_step(step: &str) -> Result<(), String> {
    // the AI tier refuses at parse time unless it is on, before any key is read
    set_ai_assertions_override(Some(true));
    let parsed = parse_flow_yaml(&format!("appId: com.t\n---\n- {step}\n"));
    set_ai_assertions_override(None);
    match parsed {
        Ok(_) => Ok(()),
        Err(e @ (ParseError::InvalidValue { .. } | ParseError::MissingField(_))) => {
            Err(e.to_string())
        }
        Err(other) => panic!("`{step}` failed outside the parser's own judgement: {other:?}"),
    }
}

fn refusal(step: &str) -> String {
    match parse_step(step) {
        Err(said) => said,
        Ok(()) => panic!("`{step}` was accepted"),
    }
}

fn header_refusal(header: &str) -> String {
    match parse_flow_yaml(&format!("{header}\n---\n- back\n")) {
        Ok(_) => panic!("a header of `{header}` was accepted"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn a_header_key_smix_does_not_act_on_is_refused_by_name() {
    let mut walked = 0;
    for (key, why) in HEADER_REFUSED {
        let said = header_refusal(&format!("appId: com.t\n{key}: x"));
        assert!(said.contains(&format!("`{key}`")), "{key}: {said}");
        assert!(said.contains(why), "{key}: {said}");
        assert!(!said.contains("unknown key"), "{key}: {said}");
        walked += 1;
    }
    // name, tags, env, onFlowStart, onFlowComplete, jsEngine, ext
    assert_eq!(walked, 7);
}

#[test]
fn a_header_key_nobody_knows_is_refused_with_the_keys_a_header_takes() {
    let said = header_refusal("appId: com.t\nappid: com.t");
    assert!(said.contains("unknown key `appid`"), "{said}");
    for key in HEADER_KEYS {
        assert!(said.contains(key), "{key} is not offered: {said}");
    }
    assert_eq!(HEADER_KEYS.len(), 3);
}

#[test]
fn the_keys_a_header_takes_parse() {
    let flow = parse_flow_yaml("appId: com.t\napp: main\nsteps:\n  - back\n").expect("parses");
    assert_eq!(flow.app_id, "com.t");
    assert_eq!(flow.app.as_deref(), Some("main"));
    assert_eq!(flow.steps.len(), 1);
}

#[test]
fn every_verb_of_the_table_has_a_row_and_no_row_is_left_over() {
    for entry in VERB_TABLE {
        assert!(
            smix_verbs::verb_keys(entry.maestro_name).is_some(),
            "{} is in the verb table and has no row of keys",
            entry.maestro_name
        );
    }
    for verb in SCRIPT_VERBS {
        assert!(smix_verbs::verb_keys(verb).is_some(), "{verb}");
        assert!(!smix_verbs::is_known_verb(verb), "{verb}");
    }
    assert_eq!(VERB_KEYS.len(), VERB_TABLE.len() + SCRIPT_VERBS.len());
    let mut names: Vec<&str> = VERB_KEYS.iter().map(|r| r.verb).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), VERB_KEYS.len(), "a verb has two rows");
    let mut dispatched = smix_adapter_maestro::dispatched_verbs();
    dispatched.sort_unstable();
    assert_eq!(dispatched, names, "the dispatch table and the rows differ");
}

fn mapping_refusal(row: &VerbKeys) -> String {
    refusal(&format!("{}: {{ {NOT_A_KEY}: 1 }}", row.verb))
}

#[test]
fn every_verb_refuses_a_key_it_does_not_read() {
    let mut walked = 0;
    let mut open = 0;
    for row in VERB_KEYS {
        let said = mapping_refusal(row);
        assert!(said.contains(row.verb), "{}: {said}", row.verb);
        assert!(said.contains(NOT_A_KEY), "{}: {said}", row.verb);
        match row.keys {
            Keys::None => {
                assert!(
                    row.takes.len() > 20,
                    "{} does not say what it takes",
                    row.verb
                );
                assert!(said.contains(row.takes), "{}: {said}", row.verb);
            }
            Keys::Only(_) | Keys::Selector(_) => {
                assert!(
                    said.contains(&format!("unknown key `{NOT_A_KEY}`")),
                    "{}: {said}",
                    row.verb
                );
            }
            Keys::Open(what) => {
                assert!(
                    what.len() > 20,
                    "{} does not say what its keys are",
                    row.verb
                );
                open += 1;
            }
        }
        walked += 1;
    }
    assert_eq!(walked, VERB_TABLE.len() + SCRIPT_VERBS.len());
    // setPermissions (permission names) and setEnvironment (device settings)
    assert_eq!(open, 2);
}

#[test]
fn a_key_a_verb_reads_is_not_refused_as_unknown() {
    let mut cells = 0;
    for row in VERB_KEYS {
        for key in row.known() {
            if let Err(said) = parse_step(&format!("{}: {{ {key}: 1 }}", row.verb)) {
                assert!(
                    !said.contains(&format!("unknown key `{key}`")),
                    "{}.{key} is in the table and the parser does not know it: {said}",
                    row.verb
                );
            }
            cells += 1;
        }
    }
    let expected: usize = VERB_KEYS.iter().map(|r| r.known().len()).sum();
    assert_eq!(cells, expected);
    assert!(cells > VERB_KEYS.len(), "walked {cells} cells");
}

#[test]
fn a_key_refused_by_name_is_refused_with_its_own_sentence() {
    let mut cells = 0;
    for row in VERB_KEYS {
        for (key, why) in row.refusals() {
            let said = refusal(&format!("{}: {{ {key}: 1 }}", row.verb));
            assert!(
                said.contains(&format!("`{key}`")),
                "{}.{key}: {said}",
                row.verb
            );
            assert!(said.contains(why), "{}.{key}: {said}", row.verb);
            assert!(!said.contains("unknown key"), "{}.{key}: {said}", row.verb);
            cells += 1;
        }
    }
    assert!(cells > VERB_KEYS.len(), "walked {cells} cells");
}

/// The flow's refusal and the command line's `--via fcm` give one reason.
#[test]
fn a_push_through_a_delivery_smix_cannot_make_is_refused_with_the_command_lines_reason() {
    for step in [
        "sendPush: { title: x, via: fcm }",
        "sendPush: { payload: a.apns, via: fcm }",
    ] {
        let said = refusal(step);
        assert!(said.contains("`via`"), "{step}: {said}");
        assert!(
            said.contains(smix_sdk::android_fcm::NO_FCM_DELIVERY),
            "{step}: {said}"
        );
    }
    assert_eq!(parse_step("sendPush: { title: x }"), Ok(()));
}

#[test]
fn a_verb_that_takes_nothing_refuses_a_value() {
    let mut walked = Vec::new();
    for row in VERB_KEYS.iter().filter(|r| r.takes_nothing()) {
        for value in ["{ x: 1 }", "com.other.app", "[a]", "3"] {
            let said = refusal(&format!("{}: {value}", row.verb));
            assert!(said.contains("takes no value"), "{}: {said}", row.verb);
            assert!(said.contains(row.takes), "{}: {said}", row.verb);
        }
        assert_eq!(parse_step(row.verb), Ok(()), "bare {}", row.verb);
        assert_eq!(
            parse_step(&format!("{}: {{}}", row.verb)),
            Ok(()),
            "{} with an empty mapping",
            row.verb
        );
        walked.push(row.verb);
    }
    // scroll, hideKeyboard, clearKeychain, stopRecording, expectLogClean,
    // clearLocation, hoverAway
    assert_eq!(walked.len(), 7, "{walked:?}");
    assert!(walked.contains(&"scroll"), "{walked:?}");
}

#[test]
fn a_form_a_verb_does_not_take_is_refused() {
    let mut cells = 0;
    for row in VERB_KEYS {
        let forms = [
            (row.bare, row.verb.to_string()),
            (row.scalar, format!("{}: zz", row.verb)),
            (row.list, format!("{}: [zz]", row.verb)),
        ];
        for (taken, step) in forms {
            if !taken {
                assert!(parse_step(&step).is_err(), "`{step}` was accepted");
                cells += 1;
            }
        }
    }
    assert!(cells > VERB_KEYS.len(), "walked {cells} cells");
}

/// maestro's arguments smix does not take, each with a word of the
/// sentence that says what to write instead.
const MAESTRO_ARGUMENTS: [(&str, &str, &str); 10] = [
    ("retryTapIfNoChange", "true", "until:"),
    ("waitToSettleTimeoutMs", "500", "until:"),
    ("childOf", "{ id: list }", "`inside: <selector>`"),
    ("containsChild", "{ id: row }", "`ancestor:`"),
    ("containsDescendants", "[{ id: row }]", "`ancestor:`"),
    ("traits", "text", "does not classify"),
    ("width", "100", "does not select by size"),
    ("height", "100", "does not select by size"),
    ("tolerance", "10", "does not select by size"),
    ("css", "\".row\"", "no structural selectors"),
];

#[test]
fn a_maestro_argument_smix_does_not_take_is_refused_by_name() {
    for (key, value, instead) in MAESTRO_ARGUMENTS {
        for step in [
            format!("tapOn: {{ id: a, {key}: {value} }}"),
            format!("assertVisible: {{ id: a, below: {{ text: b, {key}: {value} }} }}"),
            format!("extendedWaitUntil: {{ visible: {{ id: a, {key}: {value} }}, timeout: 5 }}"),
        ] {
            let said = refusal(&step);
            assert!(said.contains(&format!("`{key}`")), "{step}: {said}");
            assert!(said.contains(instead), "{step}: {said}");
            assert!(!said.contains("unknown key"), "{step}: {said}");
        }
    }
    let childof = refusal("tapOn: { id: a, childOf: { id: list } }");
    assert!(childof.contains("`ancestor: <selector>`"), "{childof}");
}
