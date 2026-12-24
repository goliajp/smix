use std::time::Duration;

use smix_runner_wire::typed::{Tapped, TappedSaid};

use crate::Platform;
use crate::container_inputs::ContainerInputs;
use crate::shared_name::NameWithheld;

/// Whether a fill at a place makes the tap that gives the field the focus,
/// or the caller already made it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceTap {
    /// The fill taps the place first.
    Make,
    /// The caller tapped the place and waited as [`PlaceTap::made`] does,
    /// and the fill only sends: a second tap on a focused field moves its
    /// caret, or selects a word.
    Made,
}

impl PlaceTap {
    /// For a caller whose own tap was just answered: gives the focus its time
    /// to move, then says the tap is made. A look at the screen after it sees
    /// what the tap moved.
    pub async fn made(platform: Platform) -> Self {
        focus_moves(platform).await;
        Self::Made
    }
}

async fn focus_moves(platform: Platform) {
    if platform == Platform::Ios {
        // focus can still be leaving the previous field when the tap answers
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// The identity carried by the request and how the driver chose it.
pub(crate) struct TappedField {
    pub(crate) identity: Option<Tapped>,
    pub(crate) said: TappedSaid,
    /// set when the element has a name and the request does not carry it
    pub(crate) withheld: Option<NameWithheld>,
    /// those of the container the caller named, when it holds several
    pub(crate) inputs: ContainerInputs,
}

impl TappedField {
    pub(crate) const NOT_ASKED: Self = Self {
        identity: None,
        said: TappedSaid::NotAsked,
        withheld: None,
        inputs: ContainerInputs::NONE,
    };

    /// A target is always sent, in key-events mode too: Android names it by
    /// a box as well, iOS by a point as well. An element with no name is
    /// judged by that place alone.
    pub(crate) async fn after_tap(platform: Platform, identity: Option<Tapped>) -> Self {
        focus_moves(platform).await;
        Self::sent(identity)
    }

    /// [`Self::after_tap`] for a fill at a place: a tap the caller made has
    /// had its wait.
    pub(crate) async fn at_place(platform: Platform, tap: PlaceTap, place: Tapped) -> Self {
        match tap {
            PlaceTap::Make => Self::after_tap(platform, Some(place)).await,
            PlaceTap::Made => Self::sent(Some(place)),
        }
    }

    fn sent(identity: Option<Tapped>) -> Self {
        Self {
            identity,
            said: TappedSaid::Sent,
            withheld: None,
            inputs: ContainerInputs::NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn ios_gives_focus_time_to_move_after_the_tap_and_android_does_not_wait() {
        let identity = Tapped::of("email", "", None);
        for (platform, delay) in [
            (Platform::Ios, Duration::from_millis(300)),
            (Platform::Android, Duration::ZERO),
        ] {
            let began = Instant::now();
            let tapped = TappedField::after_tap(platform, identity.clone()).await;
            assert_eq!(began.elapsed(), delay, "{platform:?}");
            assert_eq!(tapped.identity, identity);
            assert_eq!(tapped.said, TappedSaid::Sent);
            let began = Instant::now();
            assert_eq!(PlaceTap::made(platform).await, PlaceTap::Made);
            assert_eq!(began.elapsed(), delay, "{platform:?}, the caller's tap");
            let place = identity.clone().expect("named");
            for (tap, waits) in [(PlaceTap::Make, delay), (PlaceTap::Made, Duration::ZERO)] {
                let began = Instant::now();
                let tapped = TappedField::at_place(platform, tap, place.clone()).await;
                assert_eq!(began.elapsed(), waits, "{platform:?} {tap:?}");
                assert_eq!(tapped.said, TappedSaid::Sent);
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn both_platforms_send_the_target_named_or_placed() {
        let named = Tapped::of("email", "", None).map(|t| t.with_point([0.5, 0.25]));
        let placed = Some(Tapped {
            identifier: None,
            label: None,
            text: None,
            point: Some([0.5, 0.25]),
            shared: false,
        });
        let mut walked = 0;
        for identity in [&named, &placed, &None] {
            for platform in [Platform::Ios, Platform::Android] {
                let got = TappedField::after_tap(platform, identity.clone()).await;
                assert_eq!((got.said, &got.identity), (TappedSaid::Sent, identity));
                walked += 1;
            }
        }
        assert_eq!(walked, 6);
    }
}
