//! Reading back a change a device can show for a moment and take back: a
//! display that reads the rotation asked for while it is still turning
//! and comes to rest the other way.

use super::{BETWEEN_LOOKS, BOUND, Looked, looked};
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;

/// How long a state has to be read at every look, on end, to be the answer
/// of [`until_it_stays`].
pub const STAYS: Duration = Duration::from_millis(500);

/// How the looking of [`until_it_stays`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stayed {
    /// Every look over [`STAYS`] on end read what was asked for.
    Stayed,
    /// What was asked for was read and then read otherwise, this many
    /// times, and the last look read otherwise.
    Lost(u32),
    /// No look read what was asked for.
    Never,
}

/// Read with `look` a state that can be read as asked and then lost: the
/// answer is as asked only once every look over [`STAYS`] on end read it
/// so. A look that reads otherwise starts that count again. The looking
/// ends at a look begun [`BOUND`] or later that reads otherwise; looks
/// that read as asked are followed until they have stayed or are lost.
/// The last two reads are returned with how the looking ended; a read that
/// fails ends it at once.
pub async fn until_it_stays<T, E, Fut>(
    look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<Looked<(T, Stayed), T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_it_stays_within(BOUND, STAYS, BETWEEN_LOOKS, look, asked).await
}

async fn until_it_stays_within<T, E, Fut>(
    bound: Duration,
    stays: Duration,
    rest: Duration,
    mut look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<Looked<(T, Stayed), T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    let began = Instant::now();
    let mut as_asked_since: Option<Instant> = None;
    let mut lost = 0;
    let mut before = None;
    loop {
        let at = Instant::now();
        let read = look().await?;
        if asked(&read) {
            if at.duration_since(*as_asked_since.get_or_insert(at)) >= stays {
                return Ok(looked((read, Stayed::Stayed), before, began));
            }
        } else {
            if as_asked_since.take().is_some() {
                lost += 1;
            }
            if at.duration_since(began) >= bound {
                let ended = if lost == 0 {
                    Stayed::Never
                } else {
                    Stayed::Lost(lost)
                };
                return Ok(looked((read, ended), before, began));
            }
        }
        before = Some(read);
        tokio::time::sleep(rest).await;
    }
}

/// The sentence for a state that was read as asked and lost: `was`, what
/// was read then, with how long it had to stay and how often it was lost,
/// and `now`, what the last look read.
#[must_use]
pub fn and_did_not_stay(
    was: impl std::fmt::Display,
    lost: u32,
    now: impl std::fmt::Display,
) -> String {
    let times = if lost == 1 {
        "once".to_owned()
    } else {
        format!("{lost} times")
    };
    format!(
        "{was} and it did not stay so for {} s on end ({times} in the {} s it was looked for): {now}",
        STAYS.as_secs_f64(),
        BOUND.as_secs()
    )
}

/// What is read now of a state that was read as asked and lost, and whose
/// last two looks read two things: the `now` of [`and_did_not_stay`].
#[must_use]
pub fn read_before_then(older: impl std::fmt::Display, newer: impl std::fmt::Display) -> String {
    format!(
        "read as asked at an earlier look, then {}",
        super::at_two_looks(older, newer)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// `until_it_stays` over `read(n)` as the n-th look, 7 being what was
    /// asked for; with it the looks made and the time they took.
    async fn staying(
        read: impl Fn(u32) -> Result<u32, String>,
    ) -> (Result<(u32, Stayed), String>, u32, Duration) {
        let looks = Cell::new(0);
        let began = Instant::now();
        let last = until_it_stays(
            || {
                looks.set(looks.get() + 1);
                std::future::ready(read(looks.get()))
            },
            |n| *n == 7,
        )
        .await;
        let took = began.elapsed();
        if let Ok(last) = &last {
            assert_eq!(last.took, took, "the time it says it took");
        }
        (last.map(|last| last.read), looks.get(), took)
    }

    /// The looks a run that stays takes: its first and one per rest until
    /// the span has passed.
    fn looks_to_stay() -> u32 {
        1 + u32::try_from(STAYS.as_millis().div_ceil(BETWEEN_LOOKS.as_millis())).unwrap()
    }

    /// The looks of a state never read as asked: one per rest from the
    /// first to the one begun at the bound.
    fn looks_to_the_bound() -> u32 {
        1 + u32::try_from(BOUND.as_millis().div_ceil(BETWEEN_LOOKS.as_millis())).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn what_stays_as_asked_is_the_answer_once_the_span_has_passed() {
        let (last, looks, took) = staying(|_| Ok(7)).await;
        assert_eq!(last, Ok((7, Stayed::Stayed)));
        assert_eq!(looks, looks_to_stay(), "looks at a state that stayed");
        assert_eq!(looks, 6);
        assert_eq!(took, STAYS);
    }

    #[tokio::test(start_paused = true)]
    async fn what_reads_as_asked_once_and_then_otherwise_did_not_stay() {
        let (last, looks, took) = staying(|n| Ok(if n == 1 { 7 } else { 3 })).await;
        assert_eq!(last, Ok((3, Stayed::Lost(1))));
        assert_eq!(looks, looks_to_the_bound(), "looks until the bound");
        assert_eq!(looks, 31);
        assert_eq!(took, BOUND);
    }

    #[tokio::test(start_paused = true)]
    async fn what_is_lost_once_and_then_kept_is_the_answer_a_span_after_it_came_back() {
        // as asked at looks 1 and 2, otherwise at 3 and 4, as asked from 5
        let (last, looks, took) = staying(|n| Ok(if n == 3 || n == 4 { 3 } else { 7 })).await;
        assert_eq!(last, Ok((7, Stayed::Stayed)));
        assert_eq!(looks, 4 + looks_to_stay());
        assert_eq!(took, BETWEEN_LOOKS * 4 + STAYS);
    }

    #[tokio::test(start_paused = true)]
    async fn what_never_reads_as_asked_is_what_was_last_read_at_the_bound() {
        let (last, looks, took) = staying(|_| Ok(3)).await;
        assert_eq!(last, Ok((3, Stayed::Never)));
        assert_eq!(looks, looks_to_the_bound());
        assert_eq!(took, BOUND);
    }

    #[tokio::test(start_paused = true)]
    async fn what_reads_as_asked_at_the_bound_is_followed_until_it_stays_or_is_lost() {
        let last_inside = looks_to_the_bound();
        let (last, looks, took) = staying(|n| Ok(if n < last_inside { 3 } else { 7 })).await;
        assert_eq!(last, Ok((7, Stayed::Stayed)));
        assert_eq!(looks, last_inside - 1 + looks_to_stay());
        assert_eq!(took, BOUND + STAYS);

        // as asked for two looks at the bound, otherwise at the next
        let lost_at = last_inside + 2;
        let (last, looks, _) = staying(|n| {
            Ok(if n < last_inside || n == lost_at {
                3
            } else {
                7
            })
        })
        .await;
        assert_eq!(last, Ok((3, Stayed::Lost(1))));
        assert_eq!(looks, lost_at);
    }

    #[tokio::test(start_paused = true)]
    async fn a_read_that_fails_ends_the_looking_inside_a_run_too() {
        let read = |n| if n < 3 { Ok(7) } else { Err("offline".into()) };
        let (last, looks, _) = staying(read).await;
        assert_eq!(last, Err("offline".to_string()));
        assert_eq!(looks, 3);
    }

    #[test]
    fn the_sentence_says_the_span_and_how_often_it_was_lost() {
        assert_eq!(
            and_did_not_stay("it read 7", 1, "it reads 3"),
            "it read 7 and it did not stay so for 0.5 s on end (once in the 3 s it was looked for): it reads 3"
        );
        assert!(
            and_did_not_stay("it read 7", 2, "it reads 3").contains("(2 times in the 3 s"),
            "{}",
            and_did_not_stay("it read 7", 2, "it reads 3")
        );
        assert_eq!(BOUND.as_secs_f64().fract(), 0.0, "said in whole seconds");
    }
}
