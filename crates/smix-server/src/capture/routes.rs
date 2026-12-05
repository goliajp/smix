use super::{booted_device, start};
use crate::{error::Error, error::Result, state::AppState};
use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

// ── HTTP handlers ───────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct StartReq {
    pub udid: String,
}

#[derive(Deserialize)]
pub struct StopReq {
    pub udid: String,
}

pub async fn start_capture(
    State(st): State<AppState>,
    Json(req): Json<StartReq>,
) -> Result<Json<Value>> {
    let udid = req.udid.trim();
    if udid.is_empty() {
        return Err(Error::BadRequest("udid is required".into()));
    }
    // Claim the slot before the long bring-up, so a concurrent start for
    // the same udid loses here rather than building a second pipeline.
    {
        let mut captures = st.captures.lock().await;
        if captures.contains_key(udid) {
            return Ok(Json(json!({ "status": "already_started", "udid": udid })));
        }
        captures.insert(udid.to_string(), None);
    }
    let started = start(udid, Path::new(&st.cfg.stream_root), st.store.clone()).await;
    let mut captures = st.captures.lock().await;
    match started {
        Ok(handle) => {
            let mode = handle.mode_label();
            let stream_path = handle
                .dir()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(udid)
                .to_string();
            captures.insert(udid.to_string(), Some(handle));
            drop(captures);
            // The stream exists now, so the registry the dashboard reads
            // has to learn about it — nothing wrote that table before,
            // which is why /api/sims was empty in every real deployment
            // while capture ran fine. A failure here does not tear the
            // pipeline down (the capture is live and watchable by path)
            // but it is logged at error, because the symptom is a sim
            // that streams and never appears in the list.
            let device = booted_device(udid).await?;
            if let Err(e) = crate::stream::register_session(
                &st.store,
                udid,
                &device.name,
                &device.runtime_identifier,
                &stream_path,
            ) {
                tracing::error!(
                    udid = %udid,
                    error = %e,
                    "capture started but the sim could not be registered — it will \
                     stream without appearing in /api/sims"
                );
            }
            Ok(Json(
                json!({ "status": "started", "udid": udid, "mode": mode }),
            ))
        }
        Err(e) => {
            // Release the claim, or the device is wedged until restart.
            captures.remove(udid);
            Err(e)
        }
    }
}

pub async fn stop_capture(
    State(st): State<AppState>,
    Json(req): Json<StopReq>,
) -> Result<Json<Value>> {
    let udid = req.udid.trim();
    if udid.is_empty() {
        return Err(Error::BadRequest("udid is required".into()));
    }
    // Stop BEFORE removing: the old order removed first, so a stop()
    // that failed part-way (e.g. the valkey `srem`) dropped the handle
    // on the floor — pipeline still running, udid still in the
    // capturing set, and a retry answering 404.
    let mut captures = st.captures.lock().await;
    match captures.get_mut(udid) {
        Some(slot) => match slot.take() {
            Some(h) => match h.stop().await {
                Ok(()) => {
                    captures.remove(udid);
                    Ok(Json(json!({ "status": "stopped", "udid": udid })))
                }
                Err(e) => {
                    // Keep the slot claimed so a retry reaches this arm
                    // again instead of starting a second pipeline.
                    Err(e)
                }
            },
            // Slot claimed but the bring-up has not finished yet.
            None => Err(Error::BadRequest("capture is still starting".into())),
        },
        None => Err(Error::NotFound("not capturing".into())),
    }
}
