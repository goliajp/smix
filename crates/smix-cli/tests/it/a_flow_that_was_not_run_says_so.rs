//! `run --fail-fast` stops at the first flow that fails. Each flow after
//! it is answered for as not run: it did not fail, so it carries no
//! `ok: false` and no cause, and names the flow that stopped the run.

use crate::scratch::scratch;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Output};

/// `smix run <first> second.yaml third.yaml --fail-fast <format>` where
/// `first` is not a flow, so the run stops there (exit 4) with no runner.
fn stopped_at_the_first(dir: &Path, format: &[&str]) -> (Output, [String; 3]) {
    let path = |name: &str, content: &str| {
        let path = dir.join(name);
        std::fs::write(&path, content).expect("a file is written");
        path.to_str().expect("a utf-8 path").to_string()
    };
    let flow = "appId: smix.run.test\n---\n- launchApp\n";
    let flows = [
        path("first.yaml", "not a flow\n"),
        path("second.yaml", flow),
        path("third.yaml", flow),
    ];
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .arg("run")
        .args(&flows)
        .args(["--fail-fast", "--platform", "ios", "--runner-port", "1"])
        .args(format)
        .env("SMIX_MACHINE_DIR", dir.join("machine"))
        .env("SMIX_SIMS_JSON", dir.join("sims.json"))
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs");
    assert_eq!(
        out.status.code(),
        Some(4),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out, flows)
}

#[test]
fn a_flow_after_the_one_that_stopped_the_run_is_an_object_that_did_not_fail() {
    let dir = scratch("not-run-json");
    let (out, flows) = stopped_at_the_first(&dir, &["--json"]);
    let stdout = String::from_utf8(out.stdout).expect("utf-8");
    let said: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect();
    assert_eq!(
        said.len(),
        3,
        "one object for each flow asked for: {stdout}"
    );
    assert_eq!(said[0]["flow"], flows[0].as_str(), "{stdout}");
    assert_eq!(said[0]["ok"], false, "{stdout}");
    assert_eq!(said[0]["cause"], "flow", "{stdout}");
    let not_run: Vec<Value> = flows[1..]
        .iter()
        .map(|flow| json!({ "flow": flow, "runOutcome": "notRun", "because": flows[0] }))
        .collect();
    assert_eq!(said[1..], not_run[..], "{stdout}");
}

#[test]
fn a_flow_that_was_not_run_is_skipped_in_junit_and_on_the_summary_line() {
    let dir = scratch("not-run-junit");
    let (out, flows) = stopped_at_the_first(&dir, &["--junit"]);
    let xml = String::from_utf8(out.stdout).expect("utf-8");
    assert_eq!(xml.matches("<?xml").count(), 1, "{xml}");
    let skipped: Vec<&str> = xml
        .split("<testsuite ")
        .filter(|suite| suite.contains("<skipped"))
        .collect();
    assert_eq!(skipped.len(), 2, "a suite for each flow not run: {xml}");
    for (suite, name) in skipped.iter().zip(["second", "third"]) {
        assert!(suite.contains(r#"skipped="1""#), "{suite}");
        assert!(suite.contains(r#"failures="0""#), "{suite}");
        assert!(suite.contains(r#"errors="0""#), "{suite}");
        assert!(
            suite.contains(&format!(r#"<testcase name="{name}""#)),
            "{suite}"
        );
        assert!(suite.contains(&flows[0]), "what stopped the run: {suite}");
        assert!(!suite.contains("<failure"), "{suite}");
    }

    let stderr = String::from_utf8(out.stderr).expect("utf-8");
    let summary = format!(
        "smix run: 2 flows not run, skipped and not failed: --fail-fast stopped the run at {}",
        flows[0]
    );
    assert_eq!(
        stderr.lines().filter(|line| *line == summary).count(),
        1,
        "{stderr}"
    );
}
