use super::*;
use crate::sim_split::settle::tests::{screen, task};

const KEPT: (u32, &str) = (1, "app.a");

fn left(last: Stacks, previous: Option<Stacks>) -> Unverified {
    not_filled("emulator-5998", KEPT, &LastLooks { last, previous })
}

#[test]
fn two_apps_still_on_the_screen_are_a_screen_still_split() {
    let split = screen(vec![task(1, "app.a", 0, 500), task(2, "app.b", 500, 1000)]);
    let not = left(split.clone(), Some(split.clone()));
    assert_eq!(not.read(), Some(&arrangement(&split)));
    assert!(not.why().contains("still split"), "{not:?}");
}

/// The other app is gone and the kept one has not filled the screen: not
/// split any more, and not what was asked for either.
#[test]
fn a_kept_app_alone_and_not_over_the_whole_screen_is_not_called_split() {
    let at = |right| screen(vec![task(1, "app.a", 0, right)]);
    let same = left(at(800), Some(at(800)));
    let read = same.read().expect("read twice").json();
    assert_eq!(read["split"], false);
    assert_eq!(read["bounds"], json!([0, 0, 800, 600]));
    assert!(!same.why().contains("still split"), "{same:?}");

    let growing = left(at(800), Some(at(700)));
    let [older, newer] = growing.last_reads().expect("still changing");
    assert_eq!(older.json()["bounds"], json!([0, 0, 700, 600]));
    assert_eq!(newer.json()["bounds"], json!([0, 0, 800, 600]));

    let hidden = screen(vec![StackTask {
        visible: false,
        ..task(1, "app.a", 0, 1000)
    }]);
    let not = left(hidden.clone(), Some(hidden));
    assert!(not.why().contains("not visible"), "{not:?}");
    let none = left(screen(vec![]), Some(screen(vec![])));
    assert!(none.why().contains("no task of app.a"), "{none:?}");
}

#[test]
fn a_split_that_ended_between_the_last_two_looks_is_still_changing() {
    let split = screen(vec![task(1, "app.a", 0, 500), task(2, "app.b", 500, 1000)]);
    let alone = screen(vec![task(1, "app.a", 0, 500)]);
    let not = left(alone, Some(split));
    let [older, newer] = not.last_reads().expect("still changing");
    assert_eq!(older.json()["split"], true);
    assert_eq!(newer.json()["split"], false);
}

#[test]
fn a_screen_looked_at_once_is_not_judged() {
    let not = left(screen(vec![task(1, "app.a", 0, 500)]), None);
    assert_eq!((not.whose(), not.last_reads()), (None, None), "{not:?}");
}
