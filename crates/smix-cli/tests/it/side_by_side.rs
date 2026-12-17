//! Rows of one test driven side by side. Most of what a row takes is
//! waiting, for a bound of the product to run out or a process to end, so
//! rows driven one after another add up to what none of them needs.

/// What `drive` gives for each of `rows`, in their order. Each row has a
/// thread of its own, which a stand-in started for it belongs to, and a
/// row that panics fails the test.
pub(super) fn side_by_side<T: Sync, R: Send>(rows: &[T], drive: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|threads| {
        let driven: Vec<_> = rows
            .iter()
            .map(|row| threads.spawn(|| drive(row)))
            .collect();
        driven
            .into_iter()
            .map(|row| {
                row.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

#[test]
fn rows_are_driven_at_once_and_given_back_in_their_order() {
    let all_here = std::sync::Barrier::new(3);
    let given = side_by_side(&[1, 2, 3], |row| {
        all_here.wait();
        row * 10
    });
    assert_eq!(given, [10, 20, 30]);
}

#[test]
fn a_row_that_panics_fails_the_test() {
    let ran = std::panic::catch_unwind(|| {
        side_by_side(&[1, 2], |row| assert_eq!(*row, 1, "the second row"));
    });
    assert!(ran.is_err(), "the panic of a row was lost");
}
