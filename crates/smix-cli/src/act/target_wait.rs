//! Looking for what a command acts on before it acts, for as long as its
//! `--timeout-ms` says.

use std::time::Duration;

/// Read with `look` until `there` holds of what was read or `timeout_ms`
/// has passed, a look every 100 ms; 0 is one look. The last read is
/// returned either way, and a read that fails ends the looking at once.
pub(crate) async fn target<T, E, Fut>(
    timeout_ms: u64,
    look: impl FnMut() -> Fut,
    there: impl Fn(&T) -> bool,
) -> Result<T, E>
where
    Fut: std::future::Future<Output = Result<T, E>>,
{
    smix_sdk::looked::until_for(Duration::from_millis(timeout_ms), look, there)
        .await
        .map(|found| found.read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// `target` over a read that is there from look `arrives` on: what it
    /// returned and how many looks it made.
    async fn looked(timeout_ms: u64, arrives: u32) -> (u32, u32) {
        let looks = Cell::new(0);
        let read = target(
            timeout_ms,
            || {
                looks.set(looks.get() + 1);
                std::future::ready(Ok::<_, ()>(looks.get()))
            },
            |n| *n >= arrives,
        )
        .await;
        (read.expect("never fails"), looks.get())
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_of_0_is_one_look_whatever_was_read() {
        assert_eq!(looked(0, 3).await, (1, 1));
        assert_eq!(looked(0, 1).await, (1, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn a_timeout_looks_until_the_target_is_there() {
        let began = tokio::time::Instant::now();
        assert_eq!(looked(1000, 3).await, (3, 3));
        assert_eq!(began.elapsed(), Duration::from_millis(200));
    }

    /// A look every 100 ms from 0 to 1000 ms inclusive.
    #[tokio::test(start_paused = true)]
    async fn a_target_that_never_comes_is_looked_for_until_the_timeout() {
        let began = tokio::time::Instant::now();
        assert_eq!(looked(1000, u32::MAX).await, (11, 11));
        assert_eq!(began.elapsed(), Duration::from_millis(1000));
    }
}
