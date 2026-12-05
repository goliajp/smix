use super::hls::spawn_encoder;
use super::{
    CaptureHandle, CaptureMode, FPS, SEG_SECS, pad, wall_locked_frame_target, yuv420p_frame_bytes,
};
use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::watch;

/// simctl recordVideo rolling segments → ffprobe
/// geometry → ffmpeg decode-into-fifo → single persistent encoder with
/// wall-clock pacing. Kept as fallback when the direct path is unavailable.
pub(super) async fn start_via_record_video(
    udid: &str,
    dir: &Path,
    store: std::sync::Arc<smix_store::Store>,
) -> Result<CaptureHandle> {
    let fifo = dir.join("raw.fifo");
    make_fifo(&fifo)?;

    let (stop_tx, mut stop_rx) = watch::channel(false);

    // Record the first segment up front to learn the geometry.
    let first_mov = dir.join("_seg0.mov");
    let (rec, _) = record_mov(udid, &first_mov, SEG_SECS, &mut stop_rx).await;
    rec?;
    let (w, h) = mov_geometry(&first_mov).await?;

    let mut encoder = spawn_encoder(&fifo, dir, w, h)?;

    // Open the fifo for writing. This blocks until the encoder opens the read
    // end, so it must happen after the encoder is spawned. The rolling task
    // holds this writer for the whole pipeline lifetime — keeping it open is
    // what prevents a premature EOF between rounds.
    let fifo_path = fifo.clone();
    let writer = match tokio::time::timeout(
        Duration::from_secs(15),
        tokio::fs::OpenOptions::new().write(true).open(&fifo_path),
    )
    .await
    {
        Ok(Ok(f)) => f,
        Ok(Err(e)) => {
            let _ = encoder.kill().await;
            return Err(Error::Internal(
                anyhow::Error::new(e).context("open raw.fifo for write"),
            ));
        }
        Err(_) => {
            let _ = encoder.kill().await;
            return Err(Error::Internal(anyhow::anyhow!(
                "encoder never opened raw.fifo (timeout)"
            )));
        }
    };

    let udid_owned = udid.to_string();
    let dir_owned = dir.to_path_buf();
    let rolling = tokio::spawn(rolling_loop(
        udid_owned,
        dir_owned,
        first_mov,
        writer,
        stop_rx,
        yuv420p_frame_bytes(w, h),
    ));

    crate::capturing::add(&store, udid).map_err(|e| Error::Internal(e.into()))?;

    Ok(CaptureHandle {
        udid: udid.to_string(),
        dir: dir.to_path_buf(),
        store,
        encoder,
        mode: CaptureMode::RollingRecord { stop_tx, rolling },
    })
}

/// Rolling capture loop: feed the pre-recorded first segment, then keep
/// recording + decoding fresh segments into the fifo until stop is signalled.
///
/// Wall-clock pacing: the encoder timestamps frames purely by count /
/// FPS, so every frame the capture gaps fail to produce would slide the
/// live edge further behind real time. After each round the loop tops the
/// fifo up to `wall_locked_frame_target` by repeating the last decoded
/// frame — gaps render as a brief freeze instead of accumulating latency.
async fn rolling_loop(
    udid: String,
    dir: PathBuf,
    first_mov: PathBuf,
    mut writer: tokio::fs::File,
    mut stop_rx: watch::Receiver<bool>,
    frame_bytes: usize,
) {
    let t0 = std::time::Instant::now();
    let mut frames_written: u64 = 0;
    let mut last_frame: Vec<u8> = Vec::new();

    match decode_into(&first_mov, &mut writer, frame_bytes, &mut last_frame).await {
        Ok(n) => frames_written += n,
        Err(e) => {
            frames_written += e.frames;
            tracing::warn!(error = %e, "decode first segment failed");
        }
    }
    let _ = tokio::fs::remove_file(&first_mov).await;

    let mut idx: u32 = 1;
    loop {
        if *stop_rx.borrow() {
            break;
        }
        let mov = dir.join(format!("_seg{idx}.mov"));
        // record_mov finalizes (SIGINT) even if stop fires mid-recording, so no
        // recordVideo is ever orphaned — leaving one holds simctl's host
        // recording lock and blocks every later round / sim.
        let (rec, stopped) = record_mov(&udid, &mov, SEG_SECS, &mut stop_rx).await;
        match rec {
            Ok(()) => match decode_into(&mov, &mut writer, frame_bytes, &mut last_frame).await {
                Ok(n) => frames_written += n,
                Err(e) => {
                    frames_written += e.frames;
                    tracing::warn!(error = %e, "decode segment failed");
                }
            },
            Err(e) => {
                // Empty segment (static screen → VFR 0 frames) or transient
                // failure: warn and retry next round, do not poison the fifo.
                tracing::warn!(error = %e, "record_mov failed, skipping round");
            }
        }
        let _ = tokio::fs::remove_file(&mov).await;

        let target = wall_locked_frame_target(t0.elapsed(), FPS);
        let deficit = target.saturating_sub(frames_written);
        if deficit > 0 && !last_frame.is_empty() {
            match pad::pad(&mut writer, &last_frame, deficit).await {
                Ok(n) => frames_written += n,
                Err((n, e)) => {
                    // the fifo refused a write; every later round would too
                    tracing::error!(error = %e, frames_written = frames_written + n, "padding the fifo failed");
                    break;
                }
            }
        }

        if stopped {
            break;
        }
        idx += 1;
    }
    // Dropping `writer` here closes the fifo write end → encoder EOF → finalize.
}

/// Decode one `.mov` to CFR rawvideo (yuv420p, fixed fps) and stream it into the
/// persistent fifo writer. Forcing CFR collapses recordVideo's VFR dirty-rect
/// timing into a uniform frame cadence the single encoder can consume seamlessly.
///
/// Frames pass through in exact `frame_bytes` chunks so the caller can
/// count them and retain the last one for wall-clock gap padding. Returns
/// the number of whole frames forwarded; a trailing partial frame (decoder
/// killed mid-frame) is dropped rather than corrupting the fifo alignment.
async fn decode_into(
    mov: &Path,
    writer: &mut tokio::fs::File,
    frame_bytes: usize,
    last_frame: &mut Vec<u8>,
) -> std::result::Result<u64, pad::DecodeError> {
    let none_yet = |why: String| pad::DecodeError { frames: 0, why };
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(mov)
        .args([
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
            "-r",
            &FPS.to_string(),
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| none_yet(format!("spawn decoder ffmpeg: {e}")))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| none_yet("decoder has no stdout".into()))?;
    let forwarded = pad::forward_frames(&mut stdout, writer, frame_bytes, last_frame).await;
    // dropping the pipe lets a decoder still writing see EPIPE and end
    drop(stdout);
    let status = child.wait().await;
    let frames = forwarded?;
    match status {
        Ok(s) if s.success() => Ok(frames),
        Ok(s) => Err(pad::DecodeError {
            frames,
            why: format!("decoder ffmpeg exited {s}"),
        }),
        Err(e) => Err(pad::DecodeError {
            frames,
            why: format!("wait for decoder ffmpeg: {e}"),
        }),
    }
}

/// Record one segment via `simctl recordVideo`, finalize with SIGINT, verify.
///
/// recordVideo only flushes the moov atom on a clean SIGINT — SIGTERM (and
/// `child.kill()`, which is SIGKILL) discard the output entirely (0 bytes).
///
/// Returns `(result, stopped)` where `stopped` is true if the recording window
/// was cut short by the stop signal. Crucially, even when stop fires mid-record
/// we still SIGINT-finalize the child rather than abandoning it — an orphaned
/// recordVideo keeps simctl's host recording lock and would wedge the sim.
async fn record_mov(
    udid: &str,
    mov: &Path,
    secs: u64,
    stop_rx: &mut watch::Receiver<bool>,
) -> (Result<()>, bool) {
    let _ = tokio::fs::remove_file(mov).await;
    let spawn = Command::new("xcrun")
        .args([
            "simctl",
            "io",
            udid,
            "recordVideo",
            "--codec=h264",
            "--force",
        ])
        .arg(mov)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // kill_on_drop is a safety net only (SIGKILL loses output) — the normal
        // path below always SIGINTs first. It guards against a panic unwinding
        // past this point leaving an orphan that holds the host recording lock.
        .kill_on_drop(true)
        .spawn();
    let mut child = match spawn {
        Ok(c) => c,
        Err(e) => {
            return (
                Err(Error::Internal(
                    anyhow::Error::new(e).context("spawn recordVideo"),
                )),
                false,
            );
        }
    };

    let stopped = tokio::select! {
        _ = tokio::time::sleep(Duration::from_secs(secs)) => false,
        _ = stop_rx.changed() => true,
    };

    if let Some(pid) = child.id() {
        // SAFETY: send SIGINT to the recordVideo pid so AVAssetWriter finalizes
        // the file. `child.kill()` would SIGKILL and lose all output.
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGINT);
        }
    }
    let _ = child.wait().await;

    (mov_valid(mov).await, stopped)
}

/// True iff `mov` is non-empty and carries a decodable h264 video stream.
async fn mov_valid(mov: &Path) -> Result<()> {
    let meta = tokio::fs::metadata(mov)
        .await
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("stat recorded .mov")))?;
    if meta.len() == 0 {
        return Err(Error::Internal(anyhow::anyhow!("empty .mov: {mov:?}")));
    }
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(mov)
        .output()
        .await
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("ffprobe codec")))?;
    let codec = String::from_utf8_lossy(&out.stdout);
    if codec.contains("h264") {
        Ok(())
    } else {
        Err(Error::Internal(anyhow::anyhow!(
            "no h264 stream in {mov:?}: {codec}"
        )))
    }
}

/// Probe a recorded `.mov`'s width/height — needed to size the rawvideo encoder.
async fn mov_geometry(mov: &Path) -> Result<(u32, u32)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
        ])
        .arg(mov)
        .output()
        .await
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("ffprobe geometry")))?;
    let s = String::from_utf8_lossy(&out.stdout);
    let s = s.trim();
    let (wv, hv) = s
        .split_once('x')
        .ok_or_else(|| Error::Internal(anyhow::anyhow!("unparsable geometry: {s:?}")))?;
    let w: u32 = wv
        .trim()
        .parse()
        .map_err(|_| Error::Internal(anyhow::anyhow!("bad width: {wv:?}")))?;
    let h: u32 = hv
        .trim()
        .parse()
        .map_err(|_| Error::Internal(anyhow::anyhow!("bad height: {hv:?}")))?;
    Ok((w, h))
}

fn make_fifo(path: &Path) -> Result<()> {
    let _ = std::fs::remove_file(path);
    let c = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("fifo path to CString")))?;
    // SAFETY: mkfifo(2) on a path that does not exist; 0o600 owner rw.
    let rc = unsafe { libc::mkfifo(c.as_ptr(), 0o600) };
    if rc != 0 {
        return Err(Error::Internal(anyhow::Error::new(
            std::io::Error::last_os_error(),
        )));
    }
    Ok(())
}
