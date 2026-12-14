//! Which way up a device is turned.

/// Sim device orientation. Driver-level type; SDK exposes a 1:1
/// `MaestroOrientation` mirror for maestro yaml literal alignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// Standard upright portrait.
    Portrait,
    /// Upside-down portrait (home indicator at top).
    PortraitUpsideDown,
    /// Landscape with home indicator to the right.
    LandscapeLeft,
    /// Landscape with home indicator to the left.
    LandscapeRight,
}

impl Orientation {
    /// Wire literal sent to swift handler (`XCUIDevice.shared.orientation`
    /// switch mapping).
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::PortraitUpsideDown => "portraitUpsideDown",
            Self::LandscapeLeft => "landscapeLeft",
            Self::LandscapeRight => "landscapeRight",
        }
    }

    /// Quarter turns from portrait, the way the device is turned to face
    /// so: 0 portrait, 1 landscape-left, 2 upside down, 3 landscape-right.
    pub fn quarter_turns(self) -> u8 {
        match self {
            Self::Portrait => 0,
            Self::LandscapeLeft => 1,
            Self::PortraitUpsideDown => 2,
            Self::LandscapeRight => 3,
        }
    }
}

/// What an Android runner said of a turn it made.
///
/// Its route turns the device and then reads the display's rotation, so
/// its answer says both: a refusal named `rotation_did_not_take` is a turn
/// that was made and read otherwise, not a turn that could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    /// The display's rotation read as asked.
    Read,
    /// The turn was made and the rotation read otherwise: what the runner
    /// saw.
    ReadOtherwise(String),
}

/// The runner's name for a turn that was made and did not show.
const DID_NOT_TAKE: &str = "rotation_did_not_take";

/// The answer to `/set-orientation` as a [`Turn`], or the error it is.
fn turn_of(
    sent: Result<(), smix_runner_client::RunnerTransportError>,
) -> Result<Turn, smix_runner_client::RunnerTransportError> {
    match sent {
        Ok(()) => Ok(Turn::Read),
        Err(smix_runner_client::RunnerTransportError::RefusedNaming { kind, saw, .. })
            if kind == DID_NOT_TAKE =>
        {
            Ok(Turn::ReadOtherwise(saw))
        }
        Err(e) => Err(e),
    }
}

impl crate::AndroidDriver {
    /// Turn the device and say what its rotation read as afterwards.
    ///
    /// # Errors
    ///
    /// The runner could not be asked, or refused for another reason than
    /// the rotation it read.
    pub async fn turn(
        &self,
        orientation: Orientation,
    ) -> Result<Turn, smix_selector_resolver::failure::ExpectationFailure> {
        let sent = self.runner().set_orientation(orientation.as_wire()).await;
        match turn_of(sent) {
            Ok(turn) => Ok(turn),
            Err(e) => Err(self.failed("set_orientation", e).await),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_runner_client::RunnerTransportError;

    #[test]
    fn a_rotation_that_did_not_take_is_a_turn_made_and_read_otherwise() {
        assert_eq!(turn_of(Ok(())).unwrap(), Turn::Read);
        let did_not_take = RunnerTransportError::RefusedNaming {
            endpoint: "/set-orientation".into(),
            kind: DID_NOT_TAKE.into(),
            saw: "the display stayed at rotation 0".into(),
        };
        assert_eq!(
            turn_of(Err(did_not_take)).unwrap(),
            Turn::ReadOtherwise("the display stayed at rotation 0".into())
        );
        let other = RunnerTransportError::RefusedNaming {
            endpoint: "/set-orientation".into(),
            kind: "bad_orientation".into(),
            saw: "got 'sideways'".into(),
        };
        assert!(turn_of(Err(other)).is_err());
        let unnamed = RunnerTransportError::Refused {
            endpoint: "/set-orientation".into(),
            saw: None,
        };
        assert!(turn_of(Err(unnamed)).is_err());
    }
}
