//! The touch routes: a tap, a burst, a double tap, a long press — each
//! answered with what the touch was delivered to.

use serde::{Deserialize, Serialize};
use smix_runner_wire::{TapAtCoordResult, TreeReader};

use crate::route_limits::{BURST_HOLD_MS, BURST_INTERVAL_MS};
use crate::{HttpRunnerClient, Landed, OkEnvelope, RunnerTransportError, is_one};

impl HttpRunnerClient {
    /// `POST /tap-at-norm-coord` — Apple native UI event coord tap.
    /// `POST /tap-at-norm-coord` — the default tap path.
    ///
    /// Returns what the point turned out to be inside. It used to
    /// return nothing at all, so a caller could report "tapped" having
    /// checked only that a touch was synthesised somewhere.
    ///
    /// A runner older than the `chain` field answers without it and
    /// deserializes to an empty chain — indistinguishable on the wire
    /// from a point that landed outside everything, which is why the
    /// host treats an empty chain as its own verdict rather than as a
    /// pass.
    pub async fn tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.tap_at_norm_coord_burst(nx, ny, 1, None, None).await
    }

    /// `POST /tap-at-norm-coord` with several touches at one point.
    ///
    /// One request, `times` touches spaced by `interval_ms`, timed by
    /// the runner. Sending them one at a time costs a round trip each —
    /// measured at ~400 ms on iOS 26.5 — and leaves the spacing as
    /// whatever that round trip happened to be, which is why a gesture
    /// gated on a 500 ms inter-tap window could not be driven: a flow
    /// could not tell a slow harness from a broken app. On iOS a touch
    /// cannot start before the one before it has been delivered, about
    /// 280 ms, so a shorter interval arrives as that.
    ///
    /// `None` for either timing takes the runner's default.
    pub async fn tap_at_norm_coord_burst(
        &self,
        nx: f64,
        ny: f64,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.tap_at_norm_coord_aimed(nx, ny, times, interval_ms, hold_ms, None)
            .await
    }

    /// [`Self::tap_at_norm_coord_burst`], saying which tree the point was
    /// aimed from, so the runner reads what the touch landed on from that
    /// tree and says which it read. `None` asks for nothing, as a point
    /// that no selector aimed has no reader to name.
    pub async fn tap_at_norm_coord_aimed(
        &self,
        nx: f64,
        ny: f64,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        aimed_by: Option<TreeReader>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.tap_request(
            nx,
            ny,
            times,
            interval_ms,
            hold_ms,
            aimed_by,
            None,
            false,
            None,
        )
        .await
    }

    /// [`Self::tap_at_norm_coord_aimed`], naming the element aimed at.
    ///
    /// The runner reads what is under the point before the touch goes in;
    /// told what was aimed at, it does not send the touch when that is no
    /// longer there, and answers with [`target_gone_before_touch`]'s error.
    /// A consumer's player took its "go live" pill away by itself between
    /// the aim and the touch, and the touch went to the overlay under it.
    #[allow(
        clippy::too_many_arguments,
        reason = "The existing tap API names the target coordinates and carries the original aim and timing to the runner"
    )]
    pub async fn tap_at_norm_coord_aimed_at(
        &self,
        nx: f64,
        ny: f64,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        aimed_by: Option<TreeReader>,
        target: Option<&TapTarget>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.tap_request(
            nx,
            ny,
            times,
            interval_ms,
            hold_ms,
            aimed_by,
            target,
            false,
            None,
        )
        .await
    }

    /// A double tap on the iOS runner's tap route: two touches in one
    /// synthesise, close enough together for a double-tap recogniser,
    /// which two separate taps are not.
    pub async fn double_tap_gesture_aimed(
        &self,
        nx: f64,
        ny: f64,
        aimed_by: Option<TreeReader>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.tap_request(nx, ny, 2, None, None, aimed_by, None, true, None)
            .await
    }

    /// `POST /tap-at-norm-coord` for a fill's focus tap: the Android runner
    /// notes the field under the point that lies in `note_field`, the
    /// field's box as `[nx, ny, nw, nh]` (of no size for a fill at a place),
    /// and answers with the number of that note in
    /// [`TapAtCoordResult::field_note`]. `note_root` is the box of the root
    /// of the window the field lay in, from the same read: the runner
    /// compares the two relative to their roots.
    pub async fn tap_at_norm_coord_noting(
        &self,
        nx: f64,
        ny: f64,
        note_field: [f64; 4],
        note_root: Option<[f64; 4]>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        let note = Some((note_field, note_root));
        self.tap_request(nx, ny, 1, None, None, None, None, false, note)
            .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "This wire request preserves the tap coordinates, timing and optional aim as separate fields"
    )]
    async fn tap_request(
        &self,
        nx: f64,
        ny: f64,
        times: u32,
        interval_ms: Option<u32>,
        hold_ms: Option<u32>,
        aimed_by: Option<TreeReader>,
        aimed_at: Option<&TapTarget>,
        double_tap: bool,
        note: Option<([f64; 4], Option<[f64; 4]>)>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Req<'a> {
            nx: f64,
            ny: f64,
            #[serde(skip_serializing_if = "Option::is_none")]
            aimed_by: Option<TreeReader>,
            // A runner older than this field ignores it and touches.
            #[serde(skip_serializing_if = "Option::is_none")]
            aimed_at: Option<&'a TapTarget>,
            // Omitted for an ordinary tap, so the common case puts
            // exactly the bytes on the wire it always did — including
            // for a runner that has never heard of a burst.
            #[serde(skip_serializing_if = "is_one")]
            times: u32,
            #[serde(skip_serializing_if = "Option::is_none")]
            interval_ms: Option<u32>,
            #[serde(skip_serializing_if = "Option::is_none")]
            hold_ms: Option<u32>,
            #[serde(skip_serializing_if = "std::ops::Not::not")]
            double_tap: bool,
            #[serde(skip_serializing_if = "Option::is_none")]
            note_field: Option<[f64; 4]>,
            #[serde(skip_serializing_if = "Option::is_none")]
            note_root: Option<[f64; 4]>,
        }
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            ok: Option<bool>,
            #[serde(flatten)]
            result: TapAtCoordResult,
        }
        let longest = crate::route_limits::burst_longest(
            times,
            interval_ms.unwrap_or(BURST_INTERVAL_MS),
            hold_ms.unwrap_or(BURST_HOLD_MS),
        );
        let body: Resp = self
            .json_post_within(
                "/tap-at-norm-coord",
                &Req {
                    nx,
                    ny,
                    aimed_by,
                    aimed_at,
                    times,
                    interval_ms,
                    hold_ms,
                    double_tap,
                    note_field: note.map(|(field, _)| field),
                    note_root: note.and_then(|(_, root)| root),
                },
                None,
                crate::route_limits::wait_for_request(
                    "/tap-at-norm-coord",
                    longest,
                    self.auto_activate,
                )?,
            )
            .await?;
        OkEnvelope {
            ok: body.ok,
            error: None,
            saw: None,
        }
        .require_ok("/tap-at-norm-coord")?;
        Ok(body.result)
    }

    /// `POST /double-tap-at-norm-coord` — double-tap at
    /// viewport-normalized coord. Android runner only, backing
    /// `AndroidDriver::double_tap` after host-resolve; the iOS runner
    /// serves the same gesture as a two-touch burst on
    /// `/tap-at-norm-coord`.
    pub async fn double_tap_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.double_tap_at_norm_coord_aimed(nx, ny, None).await
    }

    /// [`Self::double_tap_at_norm_coord`], naming the tree the point was
    /// aimed from; see [`Self::tap_at_norm_coord_aimed`].
    pub async fn double_tap_at_norm_coord_aimed(
        &self,
        nx: f64,
        ny: f64,
        aimed_by: Option<TreeReader>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Req {
            nx: f64,
            ny: f64,
            #[serde(skip_serializing_if = "Option::is_none")]
            aimed_by: Option<TreeReader>,
        }
        let body: Landed = self
            .json_post("/double-tap-at-norm-coord", &Req { nx, ny, aimed_by }, None)
            .await?;
        body.into_result("/double-tap-at-norm-coord")
    }

    /// `POST /long-press-at-norm-coord` — long-press at coord
    /// with explicit duration. Android-specific.
    pub async fn long_press_at_norm_coord(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        self.long_press_at_norm_coord_aimed(nx, ny, duration_ms, None)
            .await
    }

    /// [`Self::long_press_at_norm_coord`], naming the tree the point was
    /// aimed from; see [`Self::tap_at_norm_coord_aimed`].
    pub async fn long_press_at_norm_coord_aimed(
        &self,
        nx: f64,
        ny: f64,
        duration_ms: u64,
        aimed_by: Option<TreeReader>,
    ) -> Result<TapAtCoordResult, RunnerTransportError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Req {
            nx: f64,
            ny: f64,
            duration_ms: u64,
            #[serde(skip_serializing_if = "Option::is_none")]
            aimed_by: Option<TreeReader>,
        }
        let longest = std::time::Duration::from_millis(
            duration_ms.saturating_add(crate::route_limits::PER_TOUCH_MS + 500),
        );
        let body: Landed = self
            .json_post_within(
                "/long-press-at-norm-coord",
                &Req {
                    nx,
                    ny,
                    duration_ms,
                    aimed_by,
                },
                None,
                crate::route_limits::wait_for_request(
                    "/long-press-at-norm-coord",
                    longest,
                    self.auto_activate,
                )?,
            )
            .await?;
        body.into_result("/long-press-at-norm-coord")
    }
}

/// The element a touch is aimed at, as the runner looks for it in what is
/// under the point: by identifier, else by label, else by frame — the
/// order the host judges a landing in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TapTarget {
    /// Empty when the element has none.
    pub identifier: String,
    /// Empty when the element has none.
    pub label: String,
    /// In the coordinate space the runner reports its chain in.
    pub frame: smix_screen::Rect,
}

/// The runner's note when it did not send a touch because the element
/// aimed at was no longer under the point — what it found there instead —
/// or `None` for any other error.
#[must_use]
pub fn target_gone_before_touch(e: &RunnerTransportError) -> Option<String> {
    refused_before_touch(e, "target_gone_before_touch")
}

/// The runner's note when it did not send a touch because something drawn
/// over the element aimed at — a toast, a sheet's scrim — would have taken
/// it at every part of the element it tried, or `None` for any other
/// error. Android only: the iOS runner cannot see what is drawn over what.
#[must_use]
pub fn target_covered_before_touch(e: &RunnerTransportError) -> Option<String> {
    refused_before_touch(e, "target_covered_before_touch")
}

/// The runner's note when it did not send a touch because the element
/// aimed at is not where the host saw it — it has moved since the tree
/// was read — or `None` for any other error.
#[must_use]
pub fn target_moved_before_touch(e: &RunnerTransportError) -> Option<String> {
    refused_before_touch(e, "target_moved_before_touch")
}

/// The coordinate space the runner found, when it did not send a touch
/// because the point would be read in another space than the tree's — the
/// `/coordinate-space` answer — or `None` for any other error.
#[must_use]
pub fn coordinate_space_refused(
    e: &RunnerTransportError,
) -> Option<smix_runner_wire::CoordinateSpace> {
    let RunnerTransportError::NonSuccessStatus {
        status: 409, body, ..
    } = e
    else {
        return None;
    };
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    if v.get("error")?.as_str()? != "coordinate_space_mismatch" {
        return None;
    }
    serde_json::from_value(v.get("space")?.clone()).ok()
}

fn refused_before_touch(e: &RunnerTransportError, kind: &str) -> Option<String> {
    let RunnerTransportError::NonSuccessStatus {
        status: 409, body, ..
    } = e
    else {
        return None;
    };
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    (v.get("error")?.as_str()? == kind).then(|| {
        v.get("saw")
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_owned()
    })
}
