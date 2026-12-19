//! A tap is judged from the tree it was aimed from.
//!
//! On the fixture's Compose screen coming in (2026-09-27), the semantics
//! probe had `compose_input` 150-300 ms before the accessibility projection
//! did. A tap aimed from the probe in that gap focused the field every time
//! (8 of 8), and the chain — read from the projection — held only the
//! containers, so the step failed `TAP_MISSED`. The aim and the verdict now
//! name one reader, and a runner that judged from another is not believed.

use smix_driver::{ActVerdict, HitElement, landing_outcome};
use smix_error::FailureCode;
use smix_runner_wire::{DrawnElement, HitChainEntry, TapAtCoordResult, TreeReader};
use smix_screen::Rect;
use smix_selector::Selector;

fn field() -> Selector {
    Selector::Id {
        id: "compose_input".into(),
        modifiers: Default::default(),
    }
}

fn compose_input() -> HitElement {
    HitElement {
        identifier: "compose_input".into(),
        label: String::new(),
        frame: (44.0, 225.0, 770.0, 154.0),
        behind: false,
    }
}

fn entry(id: &str, x: f64, y: f64, w: f64, h: f64) -> HitChainEntry {
    HitChainEntry {
        identifier: id.into(),
        label: String::new(),
        frame: Rect { x, y, w, h },
        behind: false,
    }
}

/// The chain under (429,302) with the field in it, and without.
fn with_field() -> Vec<HitChainEntry> {
    vec![
        entry("compose_input", 44.0, 225.0, 770.0, 154.0),
        entry("", 44.0, 180.0, 992.0, 1212.0),
        entry("", 0.0, 0.0, 1080.0, 2340.0),
    ]
}

fn containers_only() -> Vec<HitChainEntry> {
    vec![
        entry("", 44.0, 180.0, 992.0, 1212.0),
        entry("", 0.0, 136.0, 1080.0, 1300.0),
        entry("content", 0.0, 136.0, 1080.0, 2072.0),
    ]
}

fn landed(chain: Vec<HitChainEntry>, reader: Option<TreeReader>) -> TapAtCoordResult {
    TapAtCoordResult {
        chain,
        complete: true,
        reader,
        x: Some(429),
        y: Some(302),
        ..Default::default()
    }
}

fn aimed_from(reader: TreeReader) -> (f64, f64, HitElement, TreeReader) {
    (0.3972, 0.1291, compose_input(), reader)
}

#[test]
fn aimed_from_the_semantics_tree_and_found_there_is_a_hit() {
    let outcome = landing_outcome(
        &field(),
        aimed_from(TreeReader::Semantics),
        &landed(with_field(), Some(TreeReader::Semantics)),
    )
    .expect("the field is under the point in the tree that aimed");
    assert_eq!(outcome.verdict, ActVerdict::Confirmed);
}

#[test]
fn aimed_from_the_semantics_tree_and_absent_there_is_still_a_miss() {
    let err = landing_outcome(
        &field(),
        aimed_from(TreeReader::Semantics),
        &landed(containers_only(), Some(TreeReader::Semantics)),
    )
    .expect_err("a touch the aiming tree puts nowhere near the field is a miss");
    assert_eq!(err.code, FailureCode::TapMissed, "{}", err.message);
    assert!(err.message.contains("(0.3972,0.1291)"), "{}", err.message);
    assert!(err.message.contains("pixel (429,302)"), "{}", err.message);
    assert!(
        err.message.contains("judged from the semantics tree"),
        "{}",
        err.message
    );
}

#[test]
fn a_verdict_read_from_another_tree_is_not_taken_either_way() {
    // What the runner did before: aimed from the probe, judged from the
    // projection, and said nothing about which.
    let err = landing_outcome(
        &field(),
        aimed_from(TreeReader::Semantics),
        &landed(containers_only(), None),
    )
    .expect_err("a verdict from the other reader is not a verdict on this aim");
    assert_eq!(err.code, FailureCode::DriverError, "{}", err.message);
    assert!(err.message.contains("semantics"), "{}", err.message);
}

#[test]
fn a_semantics_tree_the_runner_could_not_read_is_said_as_such() {
    let mut r = landed(Vec::new(), None);
    r.complete = false;
    r.reader_error = Some("the probe did not answer".into());
    let err = landing_outcome(&field(), aimed_from(TreeReader::Semantics), &r)
        .expect_err("nothing was read, so nothing is judged");
    assert_eq!(err.code, FailureCode::DriverError, "{}", err.message);
    assert!(
        err.message.contains("the probe did not answer"),
        "{}",
        err.message
    );
}

#[test]
fn a_runner_with_one_reader_answers_for_the_accessibility_tree() {
    // iOS: the chain is the tree it aimed from, and the runner does not say.
    let outcome = landing_outcome(
        &field(),
        aimed_from(TreeReader::Accessibility),
        &landed(with_field(), None),
    )
    .expect("the one reader aimed and judged");
    assert_eq!(outcome.verdict, ActVerdict::Confirmed);
}

// A runner that had to guess which layer kept the touch says so, and a
// miss read through that guess is not a verdict: a View whose own code
// decides took the point over the target under it.
#[test]
fn a_miss_the_runner_could_not_be_sure_of_is_unconfirmed_not_failed() {
    let mut l = landed(containers_only(), Some(TreeReader::Semantics));
    l.uncertain = Some("the touch reaches id=overlay first, a View whose own code decides".into());
    let outcome = landing_outcome(&field(), aimed_from(TreeReader::Semantics), &l)
        .expect("an uncertain miss does not fail the step");
    match outcome.verdict {
        ActVerdict::Unconfirmable(why) => assert!(why.contains(r#"id="overlay" first"#), "{why}"),
        other => panic!("expected unconfirmable, got {other:?}"),
    }
}

#[test]
fn a_hit_is_a_hit_whatever_the_runner_was_unsure_of() {
    let mut l = landed(with_field(), Some(TreeReader::Semantics));
    l.uncertain = Some("somewhere else on the path".into());
    let outcome = landing_outcome(&field(), aimed_from(TreeReader::Semantics), &l).expect("hit");
    assert_eq!(outcome.verdict, ActVerdict::Confirmed);
}

fn drawn(id: &str, text: &str) -> DrawnElement {
    DrawnElement {
        identifier: id.into(),
        label: String::new(),
        text: text.into(),
        frame: entry(id, 0.0, 0.0, 400.0, 100.0).frame,
    }
}

// in the chain such an element is unnamed
#[test]
fn a_hit_on_an_element_named_by_its_text_says_the_text() {
    let mut l = landed(
        vec![entry("", 0.0, 0.0, 400.0, 100.0)],
        Some(TreeReader::Semantics),
    );
    l.several = vec![vec![drawn("", "Mon 12"), drawn("flow-path-2", "")]];
    let (nx, ny, mut aimed, reader) = aimed_from(TreeReader::Semantics);
    aimed.identifier = String::new();
    aimed.label = String::new();
    aimed.frame = (0.0, 0.0, 400.0, 100.0);
    let outcome = landing_outcome(&field(), (nx, ny, aimed, reader), &l).expect("no failure");
    let ActVerdict::Unconfirmable(why) = outcome.verdict else {
        panic!("expected unconfirmable, got {:?}", outcome.verdict);
    };
    assert!(
        why.contains("centre of text=\"Mon 12\" was inside 2") && why.contains("flow-path-2"),
        "{why}"
    );
}

// A chart draws its paths itself: their rectangles overlap at the point and
// only the chart knows whose shape was touched.
#[test]
fn a_hit_on_one_of_several_elements_a_view_draws_names_them_and_is_not_a_verdict() {
    let others = || {
        let mut l = landed(with_field(), Some(TreeReader::Semantics));
        l.chain.push(entry("flow-path-2", 0.0, 200.0, 900.0, 300.0));
        l
    };
    let mut both = others();
    both.several = vec![
        vec![drawn("bar-1", ""), drawn("bar-2", "")],
        vec![drawn("compose_input", ""), drawn("flow-path-2", "")],
    ];
    let outcome =
        landing_outcome(&field(), aimed_from(TreeReader::Semantics), &both).expect("no failure");
    let ActVerdict::Unconfirmable(why) = outcome.verdict else {
        panic!("expected unconfirmable, got {:?}", outcome.verdict);
    };
    assert!(
        why.contains("compose_input") && why.contains("flow-path-2") && !why.contains("bar-1"),
        "{why}"
    );

    // what was aimed at is not one of those the View draws: it was hit
    let mut host = others();
    host.several = vec![vec![drawn("flow-path-2", ""), drawn("flow-path-3", "")]];
    for l in [others(), host] {
        let outcome =
            landing_outcome(&field(), aimed_from(TreeReader::Semantics), &l).expect("hit");
        assert_eq!(outcome.verdict, ActVerdict::Confirmed);
    }
}

#[test]
fn a_view_that_shares_its_label_with_an_element_it_draws_was_hit() {
    let mut l = landed(with_field(), Some(TreeReader::Semantics));
    let (nx, ny, mut aimed, reader) = aimed_from(TreeReader::Semantics);
    aimed.label = "Sales".into();
    let mut bar = drawn("", "");
    bar.label = "Sales".into();
    l.several = vec![vec![bar, drawn("flow-path-2", "")]];
    let outcome = landing_outcome(&field(), (nx, ny, aimed, reader), &l).expect("hit");
    assert_eq!(outcome.verdict, ActVerdict::Confirmed);
}

#[test]
fn a_miss_beside_several_elements_a_view_draws_is_still_a_miss() {
    let mut l = landed(containers_only(), Some(TreeReader::Semantics));
    l.several = vec![vec![drawn("flow-path-1", ""), drawn("flow-path-2", "")]];
    let err = landing_outcome(&field(), aimed_from(TreeReader::Semantics), &l).expect_err("miss");
    assert_eq!(err.code, FailureCode::TapMissed, "{}", err.message);
}

/// The place judges for both platforms, and what an older runner is
/// replaced with is the pair that replaces it on either.
#[test]
fn a_runner_that_reported_nothing_is_replaced_by_stopping_it_first() {
    let mut r = landed(Vec::new(), None);
    r.complete = false;
    let aim = aimed_from(TreeReader::Accessibility);
    let err = landing_outcome(&field(), aim, &r).expect_err("nothing was reported");
    let hint = err.hint.expect("a hint");
    assert!(
        hint.contains(smix_driver::bring_up::REPLACE_RUNNER),
        "{hint}"
    );
}
