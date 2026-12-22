//! `{:?}` of what carries a typed text, a pasted one or a variable's value
//! names everything but that text.

use smix_adapter_maestro::{
    ClearAppDataArgs, InputTextIntoArgs, PasteTextArgs, RunFlowConditionalArgs, RunFlowInlineArgs,
    RunScriptArgs, SetTextArgs, Step,
};

const SECRET: &str = "hunter2-secret";

fn says(carrier: &impl std::fmt::Debug, others: &[&str]) {
    for printed in [format!("{carrier:?}"), format!("{carrier:#?}")] {
        assert!(!printed.contains("hunter2"), "{printed}");
        assert!(!others.is_empty(), "no other field was named: {printed}");
        for other in others {
            assert!(printed.contains(other), "{other} is missing: {printed}");
        }
    }
}

fn env() -> Vec<(String, String)> {
    vec![("E2E_PW".into(), SECRET.into())]
}

#[test]
fn a_text_typed_into_a_field() {
    says(
        &InputTextIntoArgs {
            selector: smix_sdk::id("password-field"),
            text: SECRET.into(),
            reads: Some(SECRET.into()),
            force_key_events: false,
        },
        &[
            "InputTextIntoArgs",
            "password-field",
            "text",
            "reads: Some(",
        ],
    );
}

#[test]
fn a_text_set_on_a_field() {
    says(
        &SetTextArgs {
            selector: Some(smix_sdk::id("password-field")),
            text: SECRET.into(),
            reads: None,
        },
        &["SetTextArgs", "password-field", "text", "reads: None"],
    );
}

#[test]
fn a_text_pasted() {
    says(
        &PasteTextArgs {
            text: Some(SECRET.into()),
            reads: None,
            force_key_events: false,
        },
        &["PasteTextArgs", "text: Some(", "reads: None"],
    );
}

#[test]
fn the_variables_of_a_subflow() {
    says(
        &RunFlowConditionalArgs {
            file: "login.yaml".into(),
            when: None,
            as_name: Some("token".into()),
            env: env(),
            opts: Default::default(),
        },
        &["login.yaml", "when: None", "token", "E2E_PW", "opts"],
    );
    says(
        &RunFlowInlineArgs {
            when: None,
            steps: vec![Step::HideKeyboard],
            env: env(),
            opts: Default::default(),
        },
        &["when: None", "HideKeyboard", "E2E_PW", "opts"],
    );
}

#[test]
fn the_variables_of_a_script() {
    says(
        &RunScriptArgs {
            source: "login.js".into(),
            when: None,
            env: env(),
            opts: Default::default(),
        },
        &["login.js", "when: None", "E2E_PW", "opts"],
    );
}

#[test]
fn the_variables_an_app_is_started_with() {
    says(
        &ClearAppDataArgs {
            launch_args: vec!["--fresh".into()],
            launch_env: env().into_iter().collect(),
        },
        &["--fresh", "E2E_PW"],
    );
}
