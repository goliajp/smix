use super::*;

use std::cell::RefCell;

pub(in crate::sim_split) const SCREEN: Bounds = Bounds {
    left: 0,
    top: 0,
    right: 1000,
    bottom: 600,
};

pub(in crate::sim_split) fn task(task_id: u32, package: &str, left: i32, right: i32) -> StackTask {
    StackTask {
        task_id,
        package: package.into(),
        bounds: Bounds {
            left,
            right,
            ..SCREEN
        },
        visible: true,
        home: false,
    }
}

pub(in crate::sim_split) fn screen(tasks: Vec<StackTask>) -> Stacks {
    Stacks {
        screen: Some(SCREEN),
        tasks,
    }
}

fn split(left: &str, right: &str, divider: i32) -> Stacks {
    screen(vec![
        task(1, left, 0, divider),
        task(2, right, divider, 1000),
    ])
}

/// `looks` in order, the last of them again at every look after it.
fn read(looks: Vec<Stacks>) -> impl Fn() -> std::future::Ready<Result<Stacks, CliError>> {
    let left = RefCell::new(looks);
    move || {
        let mut left = left.borrow_mut();
        let next = if left.len() > 1 {
            left.remove(0)
        } else {
            left[0].clone()
        };
        std::future::ready(Ok(next))
    }
}

async fn unsettled(looks: Vec<Stacks>, within: Duration) -> LastLooks {
    settle_within(read(looks), |_| false, within)
        .await
        .expect("the tasks read")
        .expect_err("never as asked")
}

fn said(looks: &LastLooks) -> Unverified {
    super::super::did_not_split("emulator-5998", "a", "b", looks)
}

#[tokio::test]
async fn the_same_other_split_at_the_last_two_looks_differs_with_what_it_reads() {
    let other = split("a", "c", 500);
    let looks = unsettled(vec![other.clone()], POLL).await;
    assert_eq!(looks.last, other);
    assert_eq!(looks.previous, Some(other.clone()));
    let not = said(&looks);
    assert_eq!(not.read(), Some(&arrangement(&other)));
    assert_eq!(not.whose(), Some(Cause::Device));
}

/// Two other pairs are both split: a yes and a yes would say nothing moved.
#[tokio::test]
async fn two_different_splits_are_still_changing_and_tell_the_two_apart() {
    let (older, newer) = (split("a", "c", 500), split("d", "b", 500));
    let looks = unsettled(vec![older.clone(), newer.clone()], POLL).await;
    let not = said(&looks);
    let [first, last] = not.last_reads().expect("still changing");
    assert_eq!((first, last), (&arrangement(&older), &arrangement(&newer)));
    assert_ne!(first, last);
    assert_eq!(first.json()["split"], true);
    assert_eq!(last.json()["split"], true);
    assert!(not.why().contains("at one look and d at"), "{not:?}");
}

#[tokio::test]
async fn a_split_that_had_time_for_one_look_is_not_judged() {
    let looks = unsettled(vec![split("a", "c", 500)], Duration::ZERO).await;
    assert_eq!(looks.previous, None);
    let not = said(&looks);
    assert_eq!((not.whose(), not.last_reads()), (None, None), "{not:?}");
}

#[tokio::test]
async fn a_divider_still_moving_gives_where_it_was_at_the_last_two_looks() {
    let at = |divider| split("a", "b", divider);
    let moving = read(vec![at(400), at(500), at(600)]);
    let not = came_to_rest("emulator-5998", at(300), moving, Duration::from_millis(350))
        .await
        .expect("the tasks read")
        .expect_err("still moving");
    let [older, newer] = not.last_reads().expect("still changing");
    assert_eq!(older.json()["primaryBounds"], json!([0, 0, 400, 600]));
    assert_eq!(newer.json()["primaryBounds"], json!([0, 0, 500, 600]));
    assert!(not.why().contains("still moving"), "{not:?}");
}

#[tokio::test]
async fn a_divider_read_twice_at_one_place_has_come_to_rest() {
    let at = |divider| split("a", "b", divider);
    let rested = read(vec![at(400)]);
    let now = came_to_rest("emulator-5998", at(300), rested, SETTLE_WITHIN)
        .await
        .expect("the tasks read")
        .expect("at rest");
    assert_eq!(now, at(400));
}
