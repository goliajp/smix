use std::time::Duration;

use smix_runner_client::{HttpRunnerClient, InputDispatchMode};
use smix_runner_wire::typed::{Tapped, TappedSaid, TypedAsk};

use crate::Platform;

/// The identity carried by the request and how the driver chose it.
pub(crate) struct TappedField {
    pub(crate) identity: Option<Tapped>,
    pub(crate) said: TappedSaid,
}

impl TappedField {
    pub(crate) const NOT_ASKED: Self = Self {
        identity: None,
        said: TappedSaid::NotAsked,
    };

    /// Android names its target by a box as well, so one is always sent.
    /// An iOS request names none for an element with no name, and none in
    /// key-events mode, where today's runner would refuse it.
    pub(crate) async fn after_tap(
        platform: Platform,
        runner: &HttpRunnerClient,
        identity: Option<Tapped>,
        ask: &TypedAsk,
    ) -> Self {
        if platform == Platform::Android {
            return Self {
                identity,
                said: TappedSaid::Sent,
            };
        }
        // focus can still be leaving the previous field when the tap answers
        tokio::time::sleep(Duration::from_millis(300)).await;
        if ask.key_events || runner.input_dispatch_mode() == Some(InputDispatchMode::KeyEvents) {
            return Self::NOT_ASKED;
        }
        let said = if identity.is_some() {
            TappedSaid::Sent
        } else {
            TappedSaid::NothingToNameIt
        };
        Self { identity, said }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn ios_gives_focus_time_to_move_after_the_tap_and_android_does_not_wait() {
        let runner = HttpRunnerClient::new(9);
        let identity = Tapped::of("email", "", None);
        for (platform, delay) in [
            (Platform::Ios, Duration::from_millis(300)),
            (Platform::Android, Duration::ZERO),
        ] {
            let began = Instant::now();
            let ask = TypedAsk::default();
            let tapped = TappedField::after_tap(platform, &runner, identity.clone(), &ask).await;
            assert_eq!(began.elapsed(), delay, "{platform:?}");
            assert_eq!(tapped.identity, identity);
            assert_eq!(tapped.said, TappedSaid::Sent);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn android_always_sends_a_target_and_ios_only_a_named_one_without_the_mode() {
        use TappedSaid::{NotAsked, NothingToNameIt, Sent};

        let plain = HttpRunnerClient::new(9);
        let mut moded = HttpRunnerClient::new(9);
        moded.set_input_dispatch_mode(InputDispatchMode::KeyEvents);
        let named = Tapped::of("email", "", None);
        let mut walked = 0;
        for (runner, key_events, identity, ios) in [
            (&plain, false, &named, Sent),
            (&plain, false, &None, NothingToNameIt),
            (&plain, true, &named, NotAsked),
            (&moded, false, &named, NotAsked),
            (&moded, false, &None, NotAsked),
        ] {
            let ask = TypedAsk {
                key_events,
                ..TypedAsk::default()
            };
            let on = |platform| TappedField::after_tap(platform, runner, identity.clone(), &ask);
            let android = on(Platform::Android).await;
            assert_eq!((android.said, &android.identity), (Sent, identity));
            let got = on(Platform::Ios).await;
            assert_eq!(got.said, ios);
            let sent = if ios == Sent { identity.clone() } else { None };
            assert_eq!(got.identity, sent);
            walked += 1;
        }
        assert_eq!(walked, 5);
    }
}
