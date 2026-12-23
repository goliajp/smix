use super::*;

/// The one JUnit document of a run across nodes, and what the run exits with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedJunit {
    pub document: String,
    pub aggregate_exit: u8,
}

/// `smix run --nodes --junit`: [`run_federation`] with each node printing
/// a JUnit document, merged into one `<testsuites>` whose suites name
/// their node in `hostname`.
pub fn run_federation_junit(
    nodes: &[NodeSpec],
    assignments: &[SlotAssignment],
    flows: &[String],
    passthrough: (&[String], &crate::values_ahead::Sent),
    pull_to: Option<&std::path::Path>,
) -> Result<MergedJunit, FederationRunError> {
    let slots = fan_out(nodes, assignments, flows, passthrough, RemoteFormat::Junit)?;
    pull_artifacts(nodes, pull_to)?;
    Ok(merge_junit(nodes, &slots)?)
}

/// Every node's suites in roster order, each with its node's name. A slot
/// that failed and printed no suite gets one holding an `<error>`, so a
/// node that was not reached is in the document and not only in the exit.
pub fn merge_junit(nodes: &[NodeSpec], slots: &[SlotResult]) -> Result<MergedJunit, ReportError> {
    let mut document = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n");
    let mut exits = Vec::new();
    for (index, spec) in nodes.iter().enumerate() {
        let hostname = format!("hostname=\"{}\"", xml_escape(&spec.name));
        for slot in slots.iter().filter(|s| s.node == index) {
            let suites = suites_of(&slot.stdout)?;
            let unanswered = NodeResult {
                name: spec.name.clone(),
                exit: slot.exit,
                reports: Vec::new(),
            };
            match NoFlowReachedAStep::of(&unanswered) {
                Some(said) if suites.is_empty() => {
                    document.push_str(&error_suite(&hostname, &spec.name, &said.error));
                }
                Some(_) | None => {
                    for suite in suites {
                        document.push_str(&suite.replacen(
                            SUITE,
                            &format!("{SUITE}{hostname} "),
                            1,
                        ));
                    }
                }
            }
            exits.push(slot.exit);
        }
    }
    document.push_str("</testsuites>\n");
    Ok(MergedJunit {
        document,
        aggregate_exit: crate::parallel::aggregate_exit(&exits),
    })
}

/// How every suite smix prints opens, up to where `hostname` goes.
const SUITE: &str = "<testsuite name=\"smix\" ";
const SUITE_END: &str = "</testsuite>\n";

/// Each `<testsuite>` element of a node's document, whole. The node's
/// stdout is read as it came: a suite that does not end is not skipped.
fn suites_of(document: &str) -> Result<Vec<&str>, ReportError> {
    let mut suites = Vec::new();
    let mut rest = document;
    while let Some(start) = rest.find(SUITE) {
        let len = rest[start..]
            .find(SUITE_END)
            .ok_or(ReportError::UnclosedSuite)?;
        let end = start + len + SUITE_END.len();
        suites.push(&rest[start..end]);
        rest = &rest[end..];
    }
    Ok(suites)
}

fn error_suite(hostname: &str, node: &str, said: &str) -> String {
    format!(
        "{SUITE}{hostname} tests=\"1\" failures=\"0\" errors=\"1\" skipped=\"0\" time=\"0.000\">\n  \
         <testcase name=\"{}\" classname=\"smix.node\" time=\"0.000\">\n      \
         <error message=\"{}\"/>\n  </testcase>\n{SUITE_END}",
        xml_escape(node),
        xml_escape(said)
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
