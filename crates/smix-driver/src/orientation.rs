//! Which way up a device is turned.

pub use smix_runner_client::Turn;

pub mod turn_read;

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
        match self.runner().turn(orientation.as_wire()).await {
            Ok(turn) => Ok(turn),
            Err(e) => Err(self.failed("set_orientation", e).await),
        }
    }
}
