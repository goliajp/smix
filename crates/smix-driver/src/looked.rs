//! Reading back a change the device finishes after the call that asked
//! for it has returned: a stopped app's process, a dismissed popup.
//!
//! One look right after the call reads the state on its way out and says
//! the change did not happen. The read is made again until it is what was
//! asked for, or for [`BOUND`]; what was read last is then the answer,
//! said with how long it was looked for.

use std::future::Future;
use std::time::Duration;
// tokio's clock, so a test that pauses time moves the bound with it
use tokio::time::Instant;

mod stays;
pub use stays::{STAYS, Stayed, and_did_not_stay, until_it_stays};

/// How long a read back keeps looking for the state that was asked for.
pub const BOUND: Duration = Duration::from_secs(3);

/// The rest between two looks.
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);

/// Read with `look` until `asked` holds of what was read or [`BOUND`] has
/// passed; the last thing read is returned either way. A read that fails
/// ends the looking at once: the failure is the answer, since a device
/// that cannot be read is not a change still on its way.
pub async fn until<T, E, Fut>(look: impl FnMut() -> Fut, asked: impl Fn(&T) -> bool) -> Result<T, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_within(BOUND, BETWEEN_LOOKS, look, asked).await
}

async fn until_within<T, E, Fut>(
    bound: Duration,
    rest: Duration,
    mut look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<T, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    let began = Instant::now();
    loop {
        let read = look().await?;
        if asked(&read) || began.elapsed() >= bound {
            return Ok(read);
        }
        tokio::time::sleep(rest).await;
    }
}

/// How the looking of [`until_settled`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// What was read needs no further look: it is what was asked for, or
    /// something more looks would read the same way.
    Answered,
    /// Two looks in a row read the same thing, and it is not what was
    /// asked for.
    Settled,
    /// [`BOUND`] passed while the asked state was still on its way, or
    /// while what was read still changed from one look to the next.
    Bound,
}

/// Read with `look` a state that can come to rest on something other than
/// what was asked: the looking ends at once when `answered` holds, ends
/// when two looks in a row read the `same` thing that is not `on_its_way`,
/// and otherwise goes on for [`BOUND`]. What was read last is returned
/// with how the looking ended; a read that fails ends it at once.
pub async fn until_settled<T, E, Fut>(
    look: impl FnMut() -> Fut,
    answered: impl Fn(&T) -> bool,
    on_its_way: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> Result<(T, Ended), E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_settled_within(BOUND, BETWEEN_LOOKS, look, answered, on_its_way, same).await
}

async fn until_settled_within<T, E, Fut>(
    bound: Duration,
    rest: Duration,
    mut look: impl FnMut() -> Fut,
    answered: impl Fn(&T) -> bool,
    on_its_way: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> Result<(T, Ended), E>
where
    Fut: Future<Output = Result<T, E>>,
{
    let began = Instant::now();
    let mut before: Option<T> = None;
    loop {
        let read = look().await?;
        if answered(&read) {
            return Ok((read, Ended::Answered));
        }
        let stayed = before.as_ref().is_some_and(|before| same(before, &read));
        if stayed && !on_its_way(&read) {
            return Ok((read, Ended::Settled));
        }
        if began.elapsed() >= bound {
            return Ok((read, Ended::Bound));
        }
        before = Some(read);
        tokio::time::sleep(rest).await;
    }
}

/// `read`, the sentence for what was last read, as [`until_settled`]
/// ended: alone, with its having stayed so across two looks, or with how
/// long it was looked for.
#[must_use]
pub fn as_it_ended(ended: Ended, read: impl std::fmt::Display) -> String {
    match ended {
        Ended::Answered => read.to_string(),
        Ended::Settled => format!("{read} and read the same at two looks in a row"),
        Ended::Bound => for_the_bound(read),
    }
}

/// `read`, the sentence for what was last read, with how long it was
/// looked for.
#[must_use]
pub fn for_the_bound(read: impl std::fmt::Display) -> String {
    format!("{read} after looking for {} s", BOUND.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const TINY: Duration = Duration::from_millis(60);
    const REST: Duration = Duration::from_millis(5);

    async fn counted(
        looks: &Cell<u32>,
        read: impl Fn(u32) -> Result<u32, String>,
        asked: u32,
    ) -> Result<u32, String> {
        until_within(
            TINY,
            REST,
            || {
                looks.set(looks.get() + 1);
                std::future::ready(read(looks.get()))
            },
            |n| *n >= asked,
        )
        .await
    }

    #[tokio::test]
    async fn the_asked_state_at_the_first_look_is_one_look() {
        let looks = Cell::new(0);
        assert_eq!(counted(&looks, Ok, 1).await, Ok(1));
        assert_eq!(looks.get(), 1);
    }

    #[tokio::test]
    async fn a_state_that_comes_later_is_looked_for_until_it_is_read() {
        let looks = Cell::new(0);
        assert_eq!(counted(&looks, Ok, 3).await, Ok(3));
        assert_eq!(looks.get(), 3);
    }

    #[tokio::test]
    async fn a_state_that_never_comes_is_what_was_last_read_once_the_bound_has_passed() {
        let looks = Cell::new(0);
        let began = Instant::now();
        let last = counted(&looks, |_| Ok(0), 1).await;
        let took = began.elapsed();
        assert_eq!(last, Ok(0));
        assert!(looks.get() > 1, "{} looks", looks.get());
        assert!(
            took >= TINY && took < TINY * 50,
            "returned after {took:?} for a bound of {TINY:?}"
        );
    }

    #[tokio::test]
    async fn a_read_that_fails_ends_the_looking() {
        let looks = Cell::new(0);
        let read = |n| if n < 2 { Ok(0) } else { Err("offline".into()) };
        assert_eq!(counted(&looks, read, 9).await, Err("offline".to_string()));
        assert_eq!(looks.get(), 2);
    }

    /// `until_settled` over `read(n)` as the n-th look: a number is as
    /// asked from `asked` on, and on its way while it is below `arrived`.
    async fn settling(
        looks: &Cell<u32>,
        read: impl Fn(u32) -> Result<u32, String>,
        asked: u32,
        arrived: u32,
    ) -> (Result<(u32, Ended), String>, Duration) {
        let began = Instant::now();
        let last = until_settled_within(
            TINY,
            REST,
            || {
                looks.set(looks.get() + 1);
                std::future::ready(read(looks.get()))
            },
            |n| *n >= asked,
            |n| *n < arrived,
            |a, b| a == b,
        )
        .await;
        (last, began.elapsed())
    }

    #[tokio::test]
    async fn what_was_asked_at_the_second_look_is_the_answer_then() {
        let looks = Cell::new(0);
        let (last, _) = settling(&looks, |n| Ok(n * 10), 20, 0).await;
        assert_eq!(last, Ok((20, Ended::Answered)));
        assert_eq!(looks.get(), 2);
    }

    #[tokio::test]
    async fn the_same_other_thing_at_two_looks_is_the_answer_at_the_second() {
        let looks = Cell::new(0);
        let (last, took) = settling(&looks, |_| Ok(5), 9, 0).await;
        assert_eq!(last, Ok((5, Ended::Settled)));
        assert_eq!(looks.get(), 2, "looks at a state that had settled");
        assert!(
            took < TINY,
            "returned after {took:?} for a bound of {TINY:?}"
        );
    }

    #[tokio::test]
    async fn what_changes_at_every_look_is_looked_at_for_the_bound() {
        let looks = Cell::new(0);
        // 5, 6, 5, 6: never the same twice, never what was asked
        let (last, took) = settling(&looks, |n| Ok(5 + n % 2), 9, 0).await;
        let Ok((read, ended)) = last else {
            panic!("{last:?}")
        };
        assert_eq!(ended, Ended::Bound, "last read {read}");
        assert!(looks.get() > 2, "{} looks", looks.get());
        assert!(
            took >= TINY && took < TINY * 50,
            "returned after {took:?} for a bound of {TINY:?}"
        );
    }

    #[tokio::test]
    async fn what_is_still_on_its_way_is_looked_at_for_the_bound_though_it_reads_the_same() {
        let looks = Cell::new(0);
        let (last, took) = settling(&looks, |_| Ok(5), 9, 6).await;
        assert_eq!(last, Ok((5, Ended::Bound)));
        assert!(looks.get() > 2, "{} looks", looks.get());
        assert!(
            took >= TINY,
            "returned after {took:?} for a bound of {TINY:?}"
        );
    }

    #[tokio::test]
    async fn a_read_that_fails_ends_the_settling_too() {
        let looks = Cell::new(0);
        let read = |n| if n < 2 { Ok(0) } else { Err("offline".into()) };
        let (last, _) = settling(&looks, read, 9, 0).await;
        assert_eq!(last, Err("offline".to_string()));
        assert_eq!(looks.get(), 2);
    }

    #[test]
    fn the_sentence_says_how_the_looking_ended() {
        let said = |ended| as_it_ended(ended, "reads 5,");
        assert_eq!(said(Ended::Answered), "reads 5,");
        assert_eq!(
            said(Ended::Settled),
            "reads 5, and read the same at two looks in a row"
        );
        assert_eq!(said(Ended::Bound), for_the_bound("reads 5,"));
    }

    #[test]
    fn the_sentence_says_the_bound_a_caller_waited() {
        assert_eq!(
            BOUND.as_secs_f64().fract(),
            0.0,
            "the bound is said in whole seconds"
        );
        assert_eq!(
            for_the_bound("still listed"),
            format!("still listed after looking for {} s", BOUND.as_secs())
        );
    }
}
