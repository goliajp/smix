use super::*;

const SUITE: &str = "<testsuite name=\"smix\" tests=\"1\" failures=\"0\" errors=\"0\" \
    skipped=\"0\" time=\"1.000\">\n  <testcase name=\"a\" classname=\"smix.flow\" \
    time=\"1.000\">\n  </testcase>\n</testsuite>\n";

fn slot(exit: u8, stdout: &str) -> SlotResult {
    SlotResult {
        node: 0,
        exit,
        stdout: stdout.to_string(),
    }
}

#[test]
fn a_suite_that_does_not_end_is_not_dropped() {
    let nodes = roster(&[("a", &["a1"])]);
    let cut = SUITE.trim_end_matches("</testsuite>\n");
    let merged = merge_junit(&nodes, &[slot(0, cut)]);
    assert!(
        matches!(merged, Err(ReportError::UnclosedSuite)),
        "{merged:?}"
    );
}

/// One device of a node lost and another answering: the lost one is in
/// the document too, and the worst exit is the run's.
#[test]
fn each_slot_of_a_node_is_in_the_document() {
    let nodes = roster(&[("a<1>", &["a1", "a2"])]);
    let printed = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{SUITE}");
    let merged = merge_junit(&nodes, &[slot(0, &printed), slot(255, "")]).expect("a document");
    assert_eq!(merged.aggregate_exit, 255);
    let document = merged.document;
    assert_eq!(document.matches("<?xml").count(), 1, "{document}");
    assert_eq!(
        document
            .matches("<testsuite name=\"smix\" hostname=\"a&lt;1&gt;\" ")
            .count(),
        2,
        "{document}"
    );
    assert_eq!(document.matches("<error ").count(), 1, "{document}");
    assert_eq!(document.matches("errors=\"1\"").count(), 1, "{document}");
}
