//! Reading back a change the device finishes after the call that asked
//! for it has returned: a stopped app's process, a dismissed popup.
//!
//! One look right after the call reads the state on its way out and says
//! the change did not happen. The read is made again until it is what was
//! asked for, or for [`BOUND`]; what was read last is then the answer,
//! with how long the looking took.

use std::future::Future;
use std::time::Duration;
// tokio's clock, so a test that pauses time moves the bound with it
use tokio::time::Instant;

mod read_once;
pub use read_once::{Platform, ReadOnceAt, ReadRule};
mod stays;
pub use stays::{STAYS, Stayed, and_did_not_stay, read_before_then, until_it_stays};
mod unverified;
pub use unverified::{AtDeadline, Differs, NotRead, Unverified};

/// How long a read back keeps looking for the state that was asked for.
pub const BOUND: Duration = Duration::from_secs(3);

/// The rest between two looks.
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);

/// The rest between two reads of a typed field, sent as `readIntervalMs`.
pub const TYPED_READ_REST: Duration =
    Duration::from_millis(smix_runner_client::route_limits::TYPED_READ_REST_MS);

/// How long a typed field is read for after the keys, sent as `readBoundMs`.
pub const TYPED_READ_BOUND: Duration =
    Duration::from_millis(smix_runner_client::route_limits::TYPED_READ_BOUND_MS);

/// How long a cleared field is read for, sent as `clearBoundMs`.
pub const CLEAR_BOUND: Duration =
    Duration::from_millis(smix_runner_client::route_limits::CLEAR_BOUND_MS);

/// How long a focus seen outside the element a fill tapped is given to arrive in it.
pub const FOCUS_AFTER_TAP: Duration =
    Duration::from_millis(smix_runner_client::route_limits::ANDROID_FOCUS_SETTLE_MS);

/// The four as every typed request is given them.
pub(crate) const TYPED: smix_runner_client::ReadBounds = smix_runner_client::ReadBounds {
    interval: TYPED_READ_REST,
    read: TYPED_READ_BOUND,
    clear: CLEAR_BOUND,
    focus: FOCUS_AFTER_TAP,
};

/// What the looking read last, with how it ended where it says so, what the
/// look before the last read, and how long it took from the start of the
/// first look to the end of the last. The reads are counted in it, so a
/// read that is slow itself makes it longer than [`BOUND`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked<T, P = T> {
    pub read: T,
    /// `None` after a single look, which can be all there was: a first read
    /// that outlasts the bound is the last.
    pub previous: Option<P>,
    pub took: Duration,
}

/// What a looking read last, apart from how long it took; a read that
/// failed ended the looking and has no time of its own.
pub fn apart<T, P, E>(looked: Result<Looked<T, P>, E>) -> (Result<T, E>, Option<Duration>) {
    match looked {
        Ok(Looked { read, took, .. }) => (Ok(read), Some(took)),
        Err(e) => (Err(e), None),
    }
}

/// [`apart`] with what the look before the last read beside the last.
#[expect(
    clippy::type_complexity,
    reason = "the pair of reads `apart` gives one of"
)]
pub fn last_two<T, P, E>(
    looked: Result<Looked<T, P>, E>,
) -> (Result<(T, Option<P>), E>, Option<Duration>) {
    match looked {
        Ok(Looked {
            read,
            previous,
            took,
        }) => (Ok((read, previous)), Some(took)),
        Err(e) => (Err(e), None),
    }
}

/// `read` and the look before it, with the time since `began`.
fn looked<T, P>(read: T, previous: Option<P>, began: Instant) -> Looked<T, P> {
    Looked {
        read,
        previous,
        took: began.elapsed(),
    }
}

/// Read with `look` until `asked` holds of what was read or [`BOUND`] has
/// passed; the last thing read is returned either way. A read that fails
/// ends the looking at once: the failure is the answer, since a device
/// that cannot be read is not a change still on its way.
pub async fn until<T, E, Fut>(
    look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<Looked<T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_within(BOUND, BETWEEN_LOOKS, look, asked).await
}

/// [`until`] for as long as the caller said instead of for [`BOUND`]; a
/// `bound` of zero is one look.
pub async fn until_for<T, E, Fut>(
    bound: Duration,
    look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<Looked<T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_within(bound, BETWEEN_LOOKS, look, asked).await
}

async fn until_within<T, E, Fut>(
    bound: Duration,
    rest: Duration,
    mut look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
) -> Result<Looked<T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    let began = Instant::now();
    let mut before = None;
    loop {
        let read = look().await?;
        if asked(&read) || began.elapsed() >= bound {
            return Ok(looked(read, before, began));
        }
        before = Some(read);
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
/// and otherwise goes on for [`BOUND`]. The last two reads are returned
/// with how the looking ended; a read that fails ends it at once.
pub async fn until_settled<T, E, Fut>(
    look: impl FnMut() -> Fut,
    answered: impl Fn(&T) -> bool,
    on_its_way: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> Result<Looked<(T, Ended), T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_settled_within(
        BOUND,
        BETWEEN_LOOKS,
        look,
        |_| false,
        answered,
        on_its_way,
        same,
    )
    .await
}

/// [`until_settled`] for a state whose asked value the device can take
/// back a moment after it was read: what `asked` holds of is the answer
/// only at the second look in a row that reads it, and a look that reads
/// it once is followed by another whatever the time. Once it is lost the
/// looking goes on as it does for any other read.
pub async fn until_kept_or_settled<T, E, Fut>(
    look: impl FnMut() -> Fut,
    asked: impl Fn(&T) -> bool,
    answered: impl Fn(&T) -> bool,
    on_its_way: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> Result<Looked<(T, Ended), T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    until_settled_within(
        BOUND,
        BETWEEN_LOOKS,
        look,
        asked,
        answered,
        on_its_way,
        same,
    )
    .await
}

async fn until_settled_within<T, E, Fut>(
    bound: Duration,
    rest: Duration,
    mut look: impl FnMut() -> Fut,
    asked_twice: impl Fn(&T) -> bool,
    answered: impl Fn(&T) -> bool,
    on_its_way: impl Fn(&T) -> bool,
    same: impl Fn(&T, &T) -> bool,
) -> Result<Looked<(T, Ended), T>, E>
where
    Fut: Future<Output = Result<T, E>>,
{
    let began = Instant::now();
    let mut before: Option<T> = None;
    loop {
        let read = look().await?;
        if asked_twice(&read) {
            if before.as_ref().is_some_and(&asked_twice) {
                return Ok(looked((read, Ended::Answered), before, began));
            }
        } else {
            if answered(&read) {
                return Ok(looked((read, Ended::Answered), before, began));
            }
            let stayed = before.as_ref().is_some_and(|before| same(before, &read));
            if stayed && !on_its_way(&read) {
                return Ok(looked((read, Ended::Settled), before, began));
            }
            if began.elapsed() >= bound {
                return Ok(looked((read, Ended::Bound), before, began));
            }
        }
        before = Some(read);
        tokio::time::sleep(rest).await;
    }
}

/// `read`, the sentence for what was last read, as [`until_settled`]
/// ended: alone, with its having stayed so across two looks, or with the
/// bound it was looked for until.
#[must_use]
pub fn as_it_ended(ended: Ended, read: impl std::fmt::Display) -> String {
    match ended {
        Ended::Answered => read.to_string(),
        Ended::Settled => format!("{read} and read the same at two looks in a row"),
        Ended::Bound => for_the_bound(read),
    }
}

/// `read`, the sentence for what was last read when the looking reached
/// [`BOUND`]. It names the bound and not the time taken, which a result
/// carries apart, so the sentence is the same however long the reads took.
#[must_use]
pub fn for_the_bound(read: impl std::fmt::Display) -> String {
    format!("{read} after looking until the {} s bound", BOUND.as_secs())
}

/// What the last two looks read where they read two things, older first.
#[must_use]
pub fn at_two_looks(older: impl std::fmt::Display, newer: impl std::fmt::Display) -> String {
    format!("{older} at one look and {newer} at the next")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_field_is_read_as_any_other_read_back() {
        assert_eq!(TYPED_READ_REST, BETWEEN_LOOKS);
        assert_eq!(TYPED_READ_BOUND, BOUND);
    }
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
        .map(|last| last.read)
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
            |_| false,
            |n| *n >= asked,
            |n| *n < arrived,
            |a, b| a == b,
        )
        .await
        .map(|last| last.read);
        (last, began.elapsed())
    }

    /// `until_kept_or_settled` over `read(n)` as the n-th look, 7 being
    /// what was asked for and nothing being on its way; with it the looks.
    async fn keeping(read: impl Fn(u32) -> u32) -> (Result<(u32, Ended), String>, u32) {
        let looks = Cell::new(0);
        let last = until_kept_or_settled(
            || {
                looks.set(looks.get() + 1);
                std::future::ready(Ok(read(looks.get())))
            },
            |n| *n == 7,
            |_| false,
            |_| false,
            |a, b| a == b,
        )
        .await
        .map(|last| last.read);
        (last, looks.get())
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_asked_is_the_answer_at_the_second_look_in_a_row_that_reads_it() {
        let began = Instant::now();
        assert_eq!(keeping(|_| 7).await, (Ok((7, Ended::Answered)), 2));
        assert_eq!(began.elapsed(), BETWEEN_LOOKS);
        // 5 and 6 are not the same twice, so the looking goes on to the two 7s
        let read = |n| if n < 3 { 4 + n } else { 7 };
        assert_eq!(keeping(read).await, (Ok((7, Ended::Answered)), 4));
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_asked_once_and_then_lost_settles_on_what_is_read_twice_after_it() {
        let read = |n| if n == 1 { 7 } else { 3 };
        assert_eq!(keeping(read).await, (Ok((3, Ended::Settled)), 3));
        // lost and read again: the second 7 in a row is the answer
        let read = |n| if n == 2 { 3 } else { 7 };
        assert_eq!(keeping(read).await, (Ok((7, Ended::Answered)), 4));
    }

    #[tokio::test(start_paused = true)]
    async fn what_was_asked_first_at_the_bound_is_looked_at_once_more() {
        let at_the_bound =
            1 + u32::try_from(BOUND.as_millis() / BETWEEN_LOOKS.as_millis()).unwrap();
        // a new number at every look until the bound, 7 from the look begun at it
        let read = move |n| if n < at_the_bound { 100 + n } else { 7 };
        let began = Instant::now();
        let (last, looks) = keeping(read).await;
        assert_eq!(last, Ok((7, Ended::Answered)));
        assert_eq!(looks, at_the_bound + 1);
        assert_eq!(looks, 32);
        assert_eq!(began.elapsed(), BOUND + BETWEEN_LOOKS);
        // 7 at the look begun at the bound and another number after it
        let read = move |n| if n == at_the_bound { 7 } else { 100 + n };
        let (last, looks) = keeping(read).await;
        assert_eq!(last, Ok((100 + at_the_bound + 1, Ended::Bound)));
        assert_eq!(looks, at_the_bound + 1);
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
            "still listed after looking until the 3 s bound"
        );
    }

    const READ_TAKES: Duration = Duration::from_secs(2);

    /// `until_settled_within` over looks that each take [`READ_TAKES`] and
    /// read `read(n)` as the n-th, `asked` being what was asked for.
    async fn slow(
        bound: Duration,
        rest: Duration,
        read: impl Fn(u32) -> u32,
        asked: u32,
    ) -> Looked<(u32, Ended), u32> {
        let looks = Cell::new(0);
        let look = || {
            looks.set(looks.get() + 1);
            let n = read(looks.get());
            async move {
                tokio::time::sleep(READ_TAKES).await;
                Ok::<_, String>(n)
            }
        };
        until_settled_within(
            bound,
            rest,
            look,
            |_| false,
            |n| *n == asked,
            |_| false,
            |a, b| a == b,
        )
        .await
        .expect("no read fails")
    }

    #[tokio::test(start_paused = true)]
    async fn two_reads_of_two_seconds_took_four_thousand_ms() {
        let last = slow(BOUND, Duration::ZERO, |_| 5, 9).await;
        assert_eq!(last.read, (5, Ended::Settled));
        assert_eq!(last.took.as_millis(), 4000);
        // the rest between the two looks is counted too
        let last = until_settled(
            || async {
                tokio::time::sleep(READ_TAKES).await;
                Ok::<_, String>(5)
            },
            |n| *n == 9,
            |_| false,
            |a, b| a == b,
        )
        .await
        .expect("no read fails");
        assert_eq!(last.read, (5, Ended::Settled));
        assert_eq!(last.took, READ_TAKES * 2 + BETWEEN_LOOKS);
    }

    #[tokio::test(start_paused = true)]
    async fn each_way_the_looking_ends_says_how_long_it_took() {
        let answered = slow(BOUND, REST, |_| 9, 9).await;
        assert_eq!(answered.read, (9, Ended::Answered));
        assert_eq!(answered.took, READ_TAKES);

        // a bound long enough for three slow reads
        let settled = slow(BOUND * 3, REST, |n| if n == 1 { 4 } else { 5 }, 9).await;
        assert_eq!(settled.read, (5, Ended::Settled));
        assert_eq!(settled.took, READ_TAKES * 3 + REST * 2);

        // a new number at every look: the third read ends past the bound
        let bound = slow(BOUND, REST, |n| n, 9).await;
        assert_eq!(bound.read, (2, Ended::Bound));
        assert_eq!(bound.took, READ_TAKES * 2 + REST);
        assert!(
            bound.took > BOUND,
            "a slow read takes the time past the bound"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_plain_looking_says_how_long_it_took() {
        let last = until(
            || async {
                tokio::time::sleep(READ_TAKES).await;
                Ok::<_, String>(0)
            },
            |n| *n == 1,
        )
        .await
        .expect("no read fails");
        assert_eq!(last.read, 0);
        assert_eq!(last.took, READ_TAKES * 2 + BETWEEN_LOOKS);
    }

    /// Each looking function over a new number at every look: its last two.
    #[tokio::test(start_paused = true)]
    async fn every_looking_gives_the_look_before_the_last() {
        let looks = Cell::new(0);
        let count = || {
            looks.set(looks.get() + 1);
            std::future::ready(Ok::<_, String>(looks.get()))
        };
        let one = until(count, |_| true).await;
        assert_eq!(last_two(one).0, Ok((1, None)));
        let two = until(count, |n| *n == 3).await;
        assert_eq!(last_two(two).0, Ok((3, Some(2))));
        let three = until(count, |n| *n == 6).await;
        assert_eq!(last_two(three).0, Ok((6, Some(5))));
        let settled = until_settled(count, |n| *n == 8, |_| false, |a, b| a == b).await;
        assert_eq!(last_two(settled).0, Ok(((8, Ended::Answered), Some(7))));
        let never = until_it_stays(count, |_| false).await;
        let (Ok(((last, Stayed::Never), Some(previous))), Some(BOUND)) = last_two(never) else {
            panic!("a number never asked for was not looked for until the bound")
        };
        assert_eq!(previous, last - 1);
    }

    /// A read that outlasts the bound is the only one.
    #[tokio::test(start_paused = true)]
    async fn a_first_look_that_reaches_the_bound_has_none_before_it() {
        let slow = || async {
            tokio::time::sleep(BOUND).await;
            Ok::<_, String>(false)
        };
        let until = until(slow, |there| *there).await;
        assert_eq!(last_two(until), (Ok((false, None)), Some(BOUND)));
        let settled = until_settled(slow, |there| *there, |_| false, |a, b| a == b).await;
        assert_eq!(last_two(settled).0, Ok(((false, Ended::Bound), None)));
    }
}
