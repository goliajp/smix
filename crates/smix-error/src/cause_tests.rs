use std::collections::BTreeMap;

use super::*;

const ERRORS_GUIDE: &str = include_str!("../../../docs/ai-guide/07-errors.md");
const TABLE_HEADING: &str = "## Whose failure it is";

/// One row of the guide's cause table: the word, and the codes filed under it.
struct Row {
    cause: String,
    codes: Vec<String>,
}

fn backticked(cell: &str) -> Vec<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// The table under the heading, read until the next heading.
fn rows_of_the_guide() -> Vec<Row> {
    let (_, after) = ERRORS_GUIDE
        .split_once(TABLE_HEADING)
        .unwrap_or_else(|| panic!("the errors guide has no `{TABLE_HEADING}` section"));
    let section = after.split("\n## ").next().expect("split yields one piece");
    section
        .lines()
        .skip_while(|l| !l.starts_with("|---"))
        .filter(|l| l.starts_with("| `"))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split('|').collect();
            assert_eq!(cells.len(), 3, "a row is cause, meaning, codes: {l}");
            let word = backticked(cells[0]);
            assert_eq!(word.len(), 1, "one cause per row: {l}");
            Row {
                cause: word[0].clone(),
                codes: backticked(cells[2]),
            }
        })
        .collect()
}

#[test]
fn there_are_seven_causes_and_each_is_one_lowercase_word() {
    let words: Vec<String> = Cause::ALL
        .iter()
        .map(|&c| {
            match c {
                Cause::Smix
                | Cause::App
                | Cause::Server
                | Cause::Host
                | Cause::Device
                | Cause::Flow
                | Cause::Unknown => {}
            }
            let wire = serde_json::to_value(c).expect("serializes");
            assert_eq!(wire, c.as_str());
            let back: Cause = serde_json::from_value(wire).expect("reads back");
            assert_eq!(back, c);
            c.as_str().to_string()
        })
        .collect();
    assert_eq!(
        words,
        ["smix", "app", "server", "host", "device", "flow", "unknown"]
    );
}

#[test]
fn the_guide_lists_the_seven_causes_in_order() {
    let in_the_guide: Vec<String> = rows_of_the_guide().into_iter().map(|r| r.cause).collect();
    let in_the_code: Vec<&str> = Cause::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(
        in_the_guide, in_the_code,
        "the cause table of docs/ai-guide/07-errors.md and `Cause` name different causes"
    );
    assert_eq!(in_the_guide.len(), 7);
}

#[test]
fn every_code_usually_has_the_cause_the_guide_files_it_under() {
    let mut filed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for row in rows_of_the_guide() {
        for code in row.codes {
            filed.entry(code).or_default().push(row.cause.clone());
        }
    }
    let mut compared = 0;
    for &code in FailureCode::ALL {
        let rows = filed.remove(code.as_str()).unwrap_or_default();
        assert_eq!(
            rows.len(),
            1,
            "{} must sit in exactly one row of the guide's cause table, found {rows:?}",
            code.as_str()
        );
        assert_eq!(
            code.usual_cause().as_str(),
            rows[0],
            "{}: `usual_cause()` and the guide's cause table disagree",
            code.as_str()
        );
        compared += 1;
    }
    assert!(
        filed.is_empty(),
        "the guide's cause table files codes smix never emits: {filed:?}"
    );
    assert_eq!(compared, 13, "every code was compared, counted here");
}
