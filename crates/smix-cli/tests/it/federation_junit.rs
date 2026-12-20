//! `run --nodes --junit` over two machines: each node prints a JUnit
//! document of its own, and this machine prints one `<testsuites>` holding
//! every node's suites, each naming its node in `hostname`.

use super::a_check_that_does_not_hold_is_a_failure::ROSTER;
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::executable;
use std::path::Path;

pub(super) const FAILED: &str = "<testsuite name=\"smix\" tests=\"1\" failures=\"1\" errors=\"0\" \
    skipped=\"0\" time=\"1.500\">\n  <testcase name=\"a\" classname=\"smix.flow\" \
    time=\"1.500\">\n      <failure type=\"smix.sdk\" message=\"m\"><![CDATA[m]]></failure>\n  \
    </testcase>\n</testsuite>\n";

/// A stand-in `ssh`: every node passes the readiness check, the node at
/// host `lost` is not reached, and any other, asked for `--junit` and not
/// for `--json`, prints the document in `near.xml` and exits `exit`.
/// Each call is a line of [`asked`]: the host and the command.
pub(super) fn ssh(host: &Host, document: &str, exit: u8) {
    let printed = host.at("near.xml");
    std::fs::write(&printed, document).expect("write a node's document");
    let (calls, input) = (host.at("ssh-calls"), host.at("ssh-input"));
    let bin = host.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    executable(
        &bin.join("ssh"),
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$3 $4\" >> '{calls}'\n\
             case \"$3 $4\" in\n\
             *'test -f'*) exit 0;;\n\
             lost*) exit 255;;\n\
             *--json*) echo 'asked for --json' >&2; exit 9;;\n\
             *--junit) cat > '{input}'-\"$3\"; cat '{printed}'; exit {exit};;\n\
             *) echo 'asked for no format' >&2; exit 9;;\n\
             esac\n"
        ),
    );
}

/// The commands the stand-in `ssh` was asked to run flows with, without
/// the readiness checks.
pub(super) fn asked(host: &Host) -> Vec<String> {
    std::fs::read_to_string(host.at("ssh-calls"))
        .expect("the stand-in was called")
        .lines()
        .filter(|call| !call.contains("test -f"))
        .map(str::to_string)
        .collect()
}

/// The values the node at `node` was sent on ssh's input, one a line.
pub(super) fn sent_to(host: &Host, node: &str) -> String {
    let input = std::fs::read_to_string(host.at(&format!("ssh-input-{node}")))
        .expect("the node was asked to run its flows");
    let value = |line: &str| -> String {
        let bytes = line
            .split('\\')
            .skip(1)
            .map(|o| u8::from_str_radix(o, 8).expect("three octal digits"))
            .collect();
        String::from_utf8(bytes).expect("what was sent is text")
    };
    let values: Vec<String> = input.lines().take_while(|l| *l != ".").map(value).collect();
    values.join("\n")
}

fn run_on_nodes(host: &Host, roster: &str) -> std::process::Output {
    run_on_nodes_with(host, roster, &[])
}

pub(super) fn run_on_nodes_with(host: &Host, roster: &str, extra: &[&str]) -> std::process::Output {
    for flow in ["a.yaml", "b.yaml"] {
        std::fs::write(host.at(flow), "appId: com.example.app\n---\n- launchApp\n")
            .expect("write a flow");
    }
    std::fs::write(host.at("nodes.yaml"), roster).expect("write a roster");
    let line = [
        "run",
        "a.yaml",
        "b.yaml",
        "--nodes",
        "nodes.yaml",
        "--junit",
    ];
    host.run(&[&line, extra].concat())
}

/// The `<testsuite …>` opening tags of `document`, in order.
fn suites(document: &str) -> Vec<&str> {
    document
        .lines()
        .filter(|line| line.starts_with("<testsuite "))
        .collect()
}

#[test]
fn the_nodes_documents_are_merged_into_one_that_names_each_node() {
    let not_run = smix_adapter_maestro::junit_not_run(Path::new("c.yaml"), Path::new("a.yaml"));
    let near = smix_adapter_maestro::junit_document(&[FAILED.to_string(), not_run]);
    let host = Host::new("junit-two-nodes");
    ssh(&host, &near, 3);
    let out = run_on_nodes(&host, ROSTER);
    assert_eq!(out.status.code(), Some(255), "{}", text(&out));
    let xml = String::from_utf8(out.stdout).expect("utf-8");
    assert!(
        xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n"),
        "{xml}"
    );
    assert!(xml.ends_with("</testsuites>\n"), "{xml}");
    assert_eq!(xml.matches("<?xml").count(), 1, "{xml}");
    assert_eq!(xml.matches("<testsuites>").count(), 1, "{xml}");

    let suites = suites(&xml);
    assert_eq!(suites.len(), 3, "two from near, one for far: {xml}");
    for suite in &suites[..2] {
        assert!(
            suite.starts_with(r#"<testsuite name="smix" hostname="near" "#),
            "{xml}"
        );
    }
    // the node's own counts and cases are kept as it printed them
    assert!(suites[0].contains(r#"failures="1""#), "{xml}");
    assert!(suites[1].contains(r#"skipped="1""#), "{xml}");
    assert_eq!(xml.matches("<skipped ").count(), 1, "{xml}");
    assert_eq!(xml.matches("<failure ").count(), 1, "{xml}");

    // a node that printed no suite and failed is a suite with an error
    assert_eq!(
        suites[2],
        r#"<testsuite name="smix" hostname="far" tests="1" failures="0" errors="1" skipped="0" time="0.000">"#,
        "{xml}"
    );
    let said = "ssh did not reach node 'far' (exit 255): none of its flows reached a step";
    assert_eq!(
        xml.matches(&format!(
            r#"<error message="{}"/>"#,
            said.replace('\'', "&apos;")
        ))
        .count(),
        1,
        "{xml}"
    );
}

#[test]
fn nodes_that_all_passed_are_one_document_with_no_error() {
    let passed = FAILED.replace("failures=\"1\"", "failures=\"0\"").replace(
        "      <failure type=\"smix.sdk\" message=\"m\"><![CDATA[m]]></failure>\n",
        "",
    );
    let host = Host::new("junit-passed");
    // one suite is the root of a node's document, with no `<testsuites>`
    ssh(&host, &smix_adapter_maestro::junit_document(&[passed]), 0);
    let out = run_on_nodes(&host, &ROSTER.replace("host: lost", "host: also-near"));
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let xml = String::from_utf8(out.stdout).expect("utf-8");
    let suites = suites(&xml);
    let hosts: Vec<bool> = ["near", "far"]
        .iter()
        .zip(&suites)
        .map(|(node, suite)| suite.contains(&format!(r#" hostname="{node}" "#)))
        .collect();
    assert_eq!(hosts, [true, true], "{xml}");
    assert_eq!(suites.len(), 2, "{xml}");
    assert_eq!(xml.matches("<error").count(), 0, "{xml}");
    assert_eq!(xml.matches("<testsuites>").count(), 1, "{xml}");
}
