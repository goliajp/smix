use std::time::Duration;

use smix_runner_client::{HttpRunnerClient, InputDispatchMode};
use smix_runner_wire::typed::{Tapped, TappedSaid};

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

    pub(crate) async fn after_tap(
        platform: Platform,
        runner: &HttpRunnerClient,
        identity: Option<Tapped>,
    ) -> Self {
        if platform == Platform::Ios {
            // focus can still be leaving the previous field when the tap answers
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        if runner.input_dispatch_mode() == Some(InputDispatchMode::KeyEvents) {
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
            let tapped = TappedField::after_tap(platform, &runner, identity.clone()).await;
            assert_eq!(began.elapsed(), delay, "{platform:?}");
            assert_eq!(tapped.identity, identity);
            assert_eq!(tapped.said, TappedSaid::Sent);
        }
    }
}
