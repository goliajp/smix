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
