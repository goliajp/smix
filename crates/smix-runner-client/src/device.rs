//! The device's own controls: its orientation, and the Digital Crown of an
//! Apple Watch or Apple Vision Pro.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{HttpRunnerClient, OkEnvelope, RunnerTransportError};

/// What the runner answered to a turn of the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnAnswer {
    /// `ok: true`, with or without a read.
    Turned,
    /// The iOS runner read the device back and it reported this
    /// orientation, in the names a turn is sent in (or `faceUp`,
    /// `faceDown`, `unknown`), which is not the one asked for.
    ReadOtherwise(String),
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

    /// `POST /set-orientation` — turn the device. `orientation` literal:
    /// "portrait" | "portraitUpsideDown" | "landscapeLeft" | "landscapeRight".
    ///
    /// The iOS runner reads the device's orientation back and answers it as
    /// `read`; a refusal that carries one says what the device reported. A
    /// runner built before it sends no `read` and its refusal reads as before.
    pub async fn set_orientation(&self, orientation: &str) -> Result<(), RunnerTransportError> {
        match self.turn_answer(orientation).await? {
            TurnAnswer::Turned => Ok(()),
            TurnAnswer::ReadOtherwise(read) => Err(RunnerTransportError::Refused {
                endpoint: "/set-orientation".to_string(),
                saw: Some(format!(
                    "the device reported {read} after the turn to {orientation}"
                )),
            }),
        }
    }

    /// `POST /set-orientation`, with a refusal that carries a read kept as
    /// the read rather than turned into an error.
    pub async fn turn_answer(&self, orientation: &str) -> Result<TurnAnswer, RunnerTransportError> {
        #[derive(Serialize)]
        struct Req<'a> {
            orientation: &'a str,
        }
        #[derive(Deserialize)]
        struct Turned {
            #[serde(flatten)]
            envelope: OkEnvelope,
            #[serde(default)]
            read: Option<String>,
        }
        let body: Turned = self
            .json_post("/set-orientation", &Req { orientation }, None)
            .await?;
        match body.read {
            Some(read) if body.envelope.ok == Some(false) && body.envelope.error.is_none() => {
                Ok(TurnAnswer::ReadOtherwise(read))
            }
            _ => body
                .envelope
                .require_ok("/set-orientation")
                .map(|()| TurnAnswer::Turned),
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
