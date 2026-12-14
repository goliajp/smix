//! The poll behind `AdbClient::wait_for_boot`, over any way of reading the
//! device, on tokio's clock so a test can pause it instead of waiting out
//! [`STEADY_FOR`].

use std::future::Future;
use std::time::Duration;

use super::{BootReading, Held, STEADY_FOR, Service, Steadiness};
use crate::{AdbError, wait};

/// Read with `read_boot` once a second until the boot holds and every service
/// `answers`, or the boot holds when `within` has run out; see
/// `AdbClient::wait_for_boot`.
pub(super) async fn hold<R, A>(
    serial: &str,
    within: Duration,
    mut read_boot: impl FnMut() -> R,
    mut answers: impl FnMut(Service) -> A,
) -> Result<Held, AdbError>
where
    R: Future<Output = Result<BootReading, AdbError>>,
    A: Future<Output = bool>,
{
    let now = || tokio::time::Instant::now().into_std();
    let deadline = wait::Deadline::from(now(), within);
    let mut steady = Steadiness::default();
    loop {
        let look = deadline.look_at(now());
        let reading = read_boot().await.unwrap_or(BootReading::NoAnswer);
        let held = steady.observe(now(), &reading);
        for service in steady.unheard() {
            if answers(service).await {
                steady.heard(service);
            }
        }
        if let Some(unanswered) = steady.hand_on(held, deadline.passed_by(look))
            && let BootReading::Answer { boot_id, .. } = &reading
        {
            return Ok(Held {
                boot_id: boot_id.clone(),
                unanswered,
            });
        }
        if deadline.passed_by(look) {
            return Err(AdbError::Malformed {
                subcommand: "getprop sys.boot_completed".to_string(),
                detail: format!(
                    "{serial} did not report a completed boot that held for {}s \
                     (last reading: {reading:?})",
                    STEADY_FOR.as_secs()
                ),
            });
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    const SERIAL: &str = "emulator-5990";

    fn booted() -> BootReading {
        BootReading::Answer {
            booted: true,
            boot_id: "id-a".into(),
        }
    }

    /// The wait over a device booted from kernel `id-a` from the first
    /// reading, on which `silent` never answers: what it handed on, and
    /// how long it took on the paused clock.
    async fn held_with_silent(silent: &[Service], within: Duration) -> (Held, Duration) {
        let began = Instant::now();
        let held = hold(
            SERIAL,
            within,
            || std::future::ready(Ok(booted())),
            |service| std::future::ready(!silent.contains(&service)),
        )
        .await
        .expect("a boot that holds is handed on");
        (held, began.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn a_boot_whose_services_answer_is_handed_on_once_it_held_steady_for() {
        assert_eq!(STEADY_FOR, Duration::from_secs(10));
        let (held, took) = held_with_silent(&[], Duration::from_secs(180)).await;
        assert_eq!(
            held,
            Held {
                boot_id: "id-a".into(),
                unanswered: vec![],
            }
        );
        assert_eq!(took, STEADY_FOR);
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_service_is_named_when_the_time_runs_out_and_not_before() {
        let within = Duration::from_secs(12);
        let mut named = 0;
        for silent in Service::ALL {
            let (held, took) = held_with_silent(&[silent], within).await;
            assert_eq!(
                held,
                Held {
                    boot_id: "id-a".into(),
                    unanswered: vec![silent],
                }
            );
            assert_eq!(took, within, "{silent:?}");
            named += 1;
        }
        assert_eq!(named, 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_boot_that_never_answers_is_said_once_the_time_runs_out() {
        let began = Instant::now();
        let failed = hold(
            SERIAL,
            Duration::from_secs(12),
            || std::future::ready(Ok(BootReading::NoAnswer)),
            |_| std::future::ready(true),
        )
        .await
        .expect_err("a boot that never held is not handed on");
        assert_eq!(began.elapsed(), Duration::from_secs(12));
        let AdbError::Malformed { subcommand, detail } = failed else {
            panic!("not the boot's own failure: {failed:?}");
        };
        assert_eq!(subcommand, "getprop sys.boot_completed");
        assert_eq!(
            detail,
            "emulator-5990 did not report a completed boot that held for 10s \
             (last reading: NoAnswer)"
        );
    }
}
