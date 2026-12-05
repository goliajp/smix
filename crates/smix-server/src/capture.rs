//! `mod capture` — sibling of `mod stream`. smix-server actively orchestrates a
//! per-sim live-HLS capture pipeline.
//!
//! The pipeline (rawvideo-pipe single-encoder):
//!
//! ```text
//!   rolling task:  simctl recordVideo (SIGINT finalize)  ──┐  decode to
//!                  → ffmpeg decode .mov to rawvideo CFR ───┤  raw.fifo
//!                                                          ▼
//!   one persistent encoder ffmpeg  reads raw.fifo  →  live HLS (mpegts)
//!                                                     <dir>/index.m3u8 + seg_*.ts
//! ```
//!
//! A single continuous encoder process is what removes per-segment
//! `EXT-X-DISCONTINUITY`: spawning one ffmpeg per recorded round restarts
//! timestamps each time. Here every recorded round is decoded to raw frames
//! and fed into the *same* encoder, so the HLS timeline stays continuous.

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Child;
use tokio::sync::watch;
use tokio::task::JoinHandle;

mod pad;

mod hls;
mod record_video;
mod routes;
use hls::try_start_direct;
use record_video::start_via_record_video;
pub use routes::{StartReq, StopReq, start_capture, stop_capture};

pub const CAPTURING_SET: &str = "smix:capturing";

const SEG_SECS: u64 = 2;
const FPS: u32 = 15;

/// Frames the fifo must have received after `elapsed` wall time so the
/// frame-count-paced encoder timeline stays locked to the wall clock.
/// recordVideo restart + decode overhead (~0.15s/round measured) yields
/// less media than wall time; without compensation the live edge drifts
/// behind ~4s per minute and the player periodically stalls/jumps.
fn wall_locked_frame_target(elapsed: Duration, fps: u32) -> u64 {
    (elapsed.as_millis() as u64).saturating_mul(fps as u64) / 1000
}

/// Bytes per rawvideo yuv420p frame; chroma planes are ceil(w/2)×ceil(h/2).
fn yuv420p_frame_bytes(w: u32, h: u32) -> usize {
    let luma = (w as usize) * (h as usize);
    let chroma = (w as usize).div_ceil(2) * (h as usize).div_ceil(2);
    luma + 2 * chroma
}

/// Live handle for one sim's capture pipeline. Dropping it does NOT stop the
/// pipeline — the rolling task detaches and keeps recording, and the encoder is
/// left running. Callers must `stop()` for a clean finalize + resource reclaim.
pub struct CaptureHandle {
    udid: String,
    dir: PathBuf,
    store: std::sync::Arc<smix_store::Store>,
    encoder: Child,
    mode: CaptureMode,
}

/// The active source feeding the encoder. Direct = `smix-capture-host` Swift
/// binary streaming raw BGRA at 30fps from CoreSimulator's IOSurface.
/// Fallback = the recordVideo rolling-segment pipeline.
enum CaptureMode {
    RollingRecord {
        stop_tx: watch::Sender<bool>,
        rolling: JoinHandle<()>,
    },
    Direct {
        host: Child,
        pump: JoinHandle<()>,
    },
}

impl CaptureMode {
    /// Wire name for the pipeline actually in use. `start` falls back
    /// from direct to rolling silently; both used to answer with a
    /// byte-identical `{"status":"started"}`, so a 30fps IOSurface
    /// stream and a 15fps recordVideo rotation were indistinguishable
    /// to every client.
    fn label(&self) -> &'static str {
        match self {
            CaptureMode::Direct { .. } => "direct",
            CaptureMode::RollingRecord { .. } => "rolling-record",
        }
    }
}

impl CaptureHandle {
    /// Which pipeline this capture is actually running.
    #[must_use]
    pub fn mode_label(&self) -> &'static str {
        self.mode.label()
    }

    pub fn udid(&self) -> &str {
        &self.udid
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Stop the pipeline cleanly. The shutdown chain is mode-specific until
    /// the encoder gets EOF; after that, every path waits the encoder out and
    /// SREMs the capturing set.
    pub async fn stop(mut self) -> Result<()> {
        match self.mode {
            CaptureMode::RollingRecord {
                stop_tx,
                mut rolling,
            } => {
                let _ = stop_tx.send(true);
                // The rolling task owns the fifo writer; once it returns, the
                // writer is dropped and the encoder gets EOF. Give the
                // in-flight round time to SIGINT-finalize + decode + drop the
                // writer, but never block forever: if a decode stalls on fifo
                // backpressure, abort the task. Aborting drops its locals —
                // including the writer (→ encoder EOF) and any child
                // (recordVideo has kill_on_drop, so it is reaped, not orphaned).
                match tokio::time::timeout(Duration::from_secs(8), &mut rolling).await {
                    Ok(_) => {}
                    Err(_) => {
                        tracing::warn!("rolling task did not finish in 8s, aborting");
                        rolling.abort();
                        let _ = (&mut rolling).await;
                    }
                }
            }
            CaptureMode::Direct { mut host, pump } => {
                // SIGINT lets the Swift binary's signal handler drain its
                // current row, close stdout, and exit 0. Stdout EOF unblocks
                // the pump task, the pump drops the encoder's stdin handle on
                // exit, and the encoder sees EOF → finalizes the HLS.
                if let Some(pid) = host.id() {
                    // SAFETY: pid is the live child we just spawned; SIGINT is
                    // safe on already-exited PIDs (kill returns ESRCH).
                    unsafe {
                        libc::kill(pid as i32, libc::SIGINT);
                    }
                }
                let _ = tokio::time::timeout(Duration::from_secs(3), host.wait()).await;
                let _ = tokio::time::timeout(Duration::from_secs(3), pump).await;
            }
        }

        match tokio::time::timeout(Duration::from_secs(10), self.encoder.wait()).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => tracing::warn!(error = %e, "encoder wait failed"),
            Err(_) => {
                tracing::warn!("encoder did not finalize in 10s, killing");
                let _ = self.encoder.kill().await;
            }
        }

        crate::capturing::remove(&self.store, &self.udid).map_err(|e| Error::Internal(e.into()))?;
        Ok(())
    }
}

/// Start the capture pipeline for a booted sim. Tries the direct-capture
/// host binary first (30fps BGRA IOSurface → ffmpeg encoder), falls back to
/// the recordVideo rolling-segment pipeline if the host binary is missing,
/// can't resolve a framebuffer, or fails to emit its geometry header within
/// 5s.
pub async fn start(
    udid: &str,
    stream_root: &Path,
    store: std::sync::Arc<smix_store::Store>,
) -> Result<CaptureHandle> {
    booted_device(udid).await?;

    let dir = stream_root.join(udid);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| Error::Internal(e.into()))?;
    // Fresh start: clear any stale playlist/segments from a previous run.
    clean_dir(&dir).await;

    match try_start_direct(udid, &dir, &store).await {
        Ok(handle) => Ok(handle),
        Err(reason) => {
            tracing::warn!(
                reason = %reason,
                "direct capture unavailable, falling back to recordVideo"
            );
            // The direct attempt may have written partial state (e.g. encoder
            // dropped a stub playlist before being killed); fresh-up again so
            // the fallback path starts from a clean dir.
            clean_dir(&dir).await;
            start_via_record_video(udid, &dir, store).await
        }
    }
}

/// Confirm the sim is booted AND return what the registry needs to
/// describe it. Two things at once because both come from one
/// `simctl list`, and because the caller has to write a
/// `stream_sessions` row naming the device.
///
/// This used to substring-match the udid against the whole text of
/// `simctl list devices booted`; the typed client parses the JSON and
/// compares the udid field, so a udid appearing anywhere in the blob
/// (a device name, another column) can no longer read as "booted".
pub(crate) async fn booted_device(udid: &str) -> Result<smix_simctl::SimctlDevice> {
    let devices = smix_simctl::SimctlClient::new()
        .list_devices()
        .await
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("simctl list devices")))?;
    let device = devices
        .into_iter()
        .find(|d| d.udid.eq_ignore_ascii_case(udid))
        .ok_or_else(|| Error::Internal(anyhow::anyhow!("no such sim: {udid}")))?;
    if device.state != "Booted" {
        return Err(Error::Internal(anyhow::anyhow!(
            "sim not booted: {udid} (state={})",
            device.state
        )));
    }
    Ok(device)
}

async fn clean_dir(dir: &Path) {
    if let Ok(mut rd) = tokio::fs::read_dir(dir).await {
        while let Ok(Some(entry)) = rd.next_entry().await {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "index.m3u8"
                || name.starts_with("seg_")
                || name.starts_with("_seg")
                || name == "raw.fifo"
            {
                let _ = tokio::fs::remove_file(entry.path()).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_target_tracks_wall_clock() {
        // 3.13s of wall time at 15fps → 46 frames (floor), not the 45 a
        // 3.00s media segment yields — the +1 is the drift compensation.
        assert_eq!(
            wall_locked_frame_target(Duration::from_millis(3130), 15),
            46
        );
        assert_eq!(wall_locked_frame_target(Duration::from_secs(60), 15), 900);
        assert_eq!(wall_locked_frame_target(Duration::ZERO, 15), 0);
    }

    #[test]
    fn yuv420p_frame_bytes_handles_odd_dims() {
        assert_eq!(yuv420p_frame_bytes(4, 4), 24);
        // odd dims: chroma planes use ceil(w/2) x ceil(h/2)
        assert_eq!(yuv420p_frame_bytes(5, 3), 15 + 2 * (3 * 2));
    }
}
