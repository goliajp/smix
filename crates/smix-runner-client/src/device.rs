//! The device's own controls: its orientation, and the Digital Crown of an
//! Apple Watch or Apple Vision Pro.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{HttpRunnerClient, OkEnvelope, RunnerTransportError};

/// What the iOS runner answered to a turn of the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnAnswer {
    /// `ok: true`, with or without a read.
    Turned,
    /// The runner read the device back and it did not report the
    /// orientation asked for.
    ReadOtherwise {
        /// What it reported at the last read, in the names a turn is sent
        /// in (or `faceUp`, `faceDown`, `unknown`).
        read: String,
        /// What it reported at the read before; `None` where there was
        /// none, or from a runner that does not say it.
        previous: Option<String>,
    },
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
    /// The turn was made and the rotation read otherwise.
    ReadOtherwise {
        /// What the runner saw, in its words.
        saw: String,
        /// The rotation at the last look, in quarter turns from the
        /// display's natural axis; `None` where no look finished.
        rotation: Option<i64>,
        /// The rotation at the look before; `None` where there was none,
        /// or from a runner that does not say it.
        previous: Option<i64>,
    },
}

/// The runner's name for a turn that was made and did not show.
const DID_NOT_TAKE: &str = "rotation_did_not_take";

#[derive(Deserialize)]
struct Turned {
    #[serde(flatten)]
    envelope: OkEnvelope,
    #[serde(default)]
    read: Option<String>,
    #[serde(default, rename = "previousRead")]
    previous_read: Option<String>,
    #[serde(default)]
    rotation: Option<i64>,
    #[serde(default, rename = "previousRotation")]
    previous_rotation: Option<i64>,
}

/// What XCTest takes for a turn of any size before the time the turn
/// itself takes: 5.3 s, measured on watchOS 27.2 for a tenth of a turn and
/// for three turns at half a turn a second (11.2 s), with a margin.
const TURN_OVERHEAD_MS: u64 = 6_000;
/// A turn at XCTest's own speed, when none is asked for: one full turn
/// added 0.4 s to the overhead above.
const DEFAULT_MS_PER_TURN: f64 = 500.0;

#[derive(Serialize)]
struct TurnReq {
    rotations: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    velocity: Option<f64>,
}

/// How long a turn of `rotations` at `velocity` turns a second takes.
fn turn_takes(rotations: f64, velocity: Option<f64>) -> Duration {
    let turning = match velocity {
        Some(v) => rotations.abs() / v * 1000.0,
        None => rotations.abs() * DEFAULT_MS_PER_TURN,
    };
    Duration::from_millis(TURN_OVERHEAD_MS + turning.ceil() as u64)
}

impl HttpRunnerClient {
    /// `GET /accessibility` — the device's accessibility settings as an app
    /// on it reads them, in the runner's platform's own names.
    pub async fn accessibility(&self) -> Result<serde_json::Value, RunnerTransportError> {
        self.json_get("/accessibility", None).await
    }

    /// `GET /windows` — the windows the Android runner's accessibility
    /// connection lists, the ones whose root it cannot read included.
    pub async fn windows(&self) -> Result<smix_runner_wire::Windows, RunnerTransportError> {
        self.json_get("/windows", None).await
    }

    /// `POST /set-orientation` — turn the device. `orientation` literal:
    /// "portrait" | "portraitUpsideDown" | "landscapeLeft" | "landscapeRight".
    ///
    /// The iOS runner reads the device's orientation back and answers it as
    /// `read`; a refusal that carries one says what the device reported. A
    /// runner built before it sends no `read` and its refusal reads as before.
    pub async fn set_orientation(&self, orientation: &str) -> Result<(), RunnerTransportError> {
        match self.turn_answer(orientation).await? {
            TurnAnswer::Turned => Ok(()),
            TurnAnswer::ReadOtherwise { read, .. } => Err(RunnerTransportError::Refused {
                endpoint: "/set-orientation".to_string(),
                saw: Some(format!(
                    "the device reported {read} after the turn to {orientation}"
                )),
            }),
        }
    }

    async fn turned(&self, orientation: &str) -> Result<Turned, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            orientation: &'a str,
        }
        self.json_post("/set-orientation", &Req { orientation }, None)
            .await
    }

    /// `POST /set-orientation` on an iOS runner, with a refusal that carries
    /// a read kept as the read rather than turned into an error.
    pub async fn turn_answer(&self, orientation: &str) -> Result<TurnAnswer, RunnerTransportError> {
        let body = self.turned(orientation).await?;
        match body.read {
            Some(read) if body.envelope.ok == Some(false) && body.envelope.error.is_none() => {
                Ok(TurnAnswer::ReadOtherwise {
                    read,
                    previous: body.previous_read,
                })
            }
            _ => body
                .envelope
                .require_ok("/set-orientation")
                .map(|()| TurnAnswer::Turned),
        }
    }

    /// `POST /set-orientation` on an Android runner, with a rotation that
    /// did not take kept as what was read rather than turned into an error.
    pub async fn turn(&self, orientation: &str) -> Result<Turn, RunnerTransportError> {
        let body = self.turned(orientation).await?;
        match body.envelope.require_ok("/set-orientation") {
            Ok(()) => Ok(Turn::Read),
            Err(RunnerTransportError::RefusedNaming { kind, saw, .. }) if kind == DID_NOT_TAKE => {
                Ok(Turn::ReadOtherwise {
                    saw,
                    // -1 is the runner's word for no look that finished
                    rotation: body.rotation.filter(|rotation| *rotation >= 0),
                    previous: body.previous_rotation,
                })
            }
            Err(e) => Err(e),
        }
    }

    /// `POST /rotate-crown` — turn the Digital Crown `rotations` turns, at `velocity` turns a
    /// second when given. One is a full turn; a positive turn scrolls a
    /// list on towards its later rows. A device with no crown refuses by
    /// name.
    pub async fn rotate_crown(
        &self,
        rotations: f64,
        velocity: Option<f64>,
    ) -> Result<(), RunnerTransportError> {
        let body: OkEnvelope = self
            .json_post_within(
                "/rotate-crown",
                &TurnReq {
                    rotations,
                    velocity,
                },
                None,
                crate::route_limits::wait_for_request(
                    "/rotate-crown",
                    turn_takes(rotations, velocity),
                    self.auto_activate,
                )?,
            )
            .await?;
        body.require_ok("/rotate-crown")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_takes_the_overhead_and_its_own_time() {
        assert_eq!(turn_takes(3.0, Some(0.5)), Duration::from_millis(12_000));
        assert_eq!(turn_takes(-0.1, None), Duration::from_millis(6_050));
    }

    #[test]
    fn the_body_leaves_out_a_speed_not_asked_for() {
        let v = serde_json::to_value(TurnReq {
            rotations: -1.5,
            velocity: None,
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({ "rotations": -1.5 }));
    }
}
