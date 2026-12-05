use crate::*;

/// Arguments for [`Step::SetWindowSize`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetWindowSizeArgs {
    /// Width and height in dp, the caption bar included.
    pub size: smix_input::WindowSize,
}

/// Arguments for [`Step::SetLocation`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetLocationArgs {
    /// Latitude in decimal degrees.
    pub latitude: f64,
    /// Longitude in decimal degrees.
    pub longitude: f64,
}

/// Arguments for [`Step::Travel`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TravelArgs {
    /// Ordered waypoints (lat, lng). ≥2 required (enforced by parser).
    pub points: Vec<(f64, f64)>,
    /// Optional travel speed in m/s (forwarded to `simctl location
    /// start --speed=...`).
    pub speed_mps: Option<f64>,
}

/// Arguments for [`Step::SetOrientation`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetOrientationArgs {
    /// Orientation literal aligned with maestro yaml.
    pub orientation: smix_sdk::MaestroOrientation,
}

/// Arguments for [`Step::SetPosture`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetPostureArgs {
    /// How far the device is opened.
    pub posture: smix_sdk::Posture,
}

/// Arguments for [`Step::RotateCrown`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RotateCrownArgs {
    /// Turns of the crown.
    pub rotations: f64,
    /// Turns a second, when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity: Option<f64>,
}
