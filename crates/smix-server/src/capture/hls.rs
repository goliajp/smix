use super::{CaptureHandle, CaptureMode, FPS};
use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::{Child, Command};

/// Parse a `WxH\n` geometry header from `smix-capture-host`'s stderr.
fn parse_geometry_line(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.trim().split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Attempt the direct-capture path. Returns the wired `CaptureHandle` on
/// success; on any failure (binary missing, geometry header timeout, encoder
/// spawn) returns a human-readable reason string for the warn log + fallback.
pub(super) async fn try_start_direct(
    udid: &str,
    dir: &Path,
    store: &std::sync::Arc<smix_store::Store>,
) -> std::result::Result<CaptureHandle, String> {
    use tokio::io::{AsyncBufReadExt, BufReader};

    let bin = std::env::var_os("SMIX_CAPTURE_HOST_BIN").map_or_else(
        || PathBuf::from("swift-bridge/.build/release/smix-capture-host"),
        PathBuf::from,
    );
    if !bin.exists() {
        return Err(format!("smix-capture-host not found at {bin:?}"));
    }

    let mut host = Command::new(&bin)
        .arg(udid)
        .arg("30")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("spawn capture-host: {e}"))?;

    let stderr_pipe = host
        .stderr
        .take()
        .ok_or_else(|| "capture-host stderr not piped".to_string())?;
    let mut stderr_reader = BufReader::new(stderr_pipe);
    let mut header = String::new();
    let read_res =
        tokio::time::timeout(Duration::from_secs(5), stderr_reader.read_line(&mut header)).await;
    let (w, h) = match read_res {
        Ok(Ok(n)) if n > 0 => parse_geometry_line(&header)
            .ok_or_else(|| format!("invalid WxH header from capture-host: {header:?}"))?,
        Ok(Ok(_)) => {
            let _ = host.kill().await;
            return Err("capture-host exited before sending WxH header".into());
        }
        Ok(Err(e)) => {
            let _ = host.kill().await;
            return Err(format!("read WxH header: {e}"));
        }
        Err(_) => {
            let _ = host.kill().await;
            return Err("WxH header not received within 5s".into());
        }
    };

    // Drain remaining stderr in background so capture-host never blocks on a
    // full pipe (the lifetime of this task is bounded by host's exit — when
    // host's stderr closes, `lines.next_line()` returns None and the task
    // exits naturally).
    tokio::spawn(async move {
        let mut lines = stderr_reader.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            tracing::debug!(line = %line, "capture-host stderr");
        }
    });

    let mut encoder =
        spawn_encoder_direct(dir, w, h).map_err(|e| format!("spawn direct encoder: {e}"))?;
    let mut encoder_stdin = encoder
        .stdin
        .take()
        .ok_or_else(|| "encoder stdin not piped".to_string())?;
    let mut host_stdout = host
        .stdout
        .take()
        .ok_or_else(|| "capture-host stdout not piped".to_string())?;
    // Pump host BGRA → encoder stdin. tokio::io::copy reuses a small buffer
    // (default 8KB) and yields cooperatively, so 38MB/s @ 1206×2622 stays well
    // under one core. The task ends naturally when host's stdout closes (on
    // SIGINT during `stop()` or unexpected crash).
    let pump = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut host_stdout, &mut encoder_stdin).await;
    });

    crate::capturing::add(store, udid).map_err(|e| format!("record capturing: {e}"))?;

    Ok(CaptureHandle {
        udid: udid.to_string(),
        dir: dir.to_path_buf(),
        store: store.clone(),
        encoder,
        mode: CaptureMode::Direct { host, pump },
    })
}

/// Spawn the single persistent encoder: read CFR rawvideo from `fifo`, emit a
/// continuous live HLS playlist (no append_list — one process, one timeline).
/// Encoder for the direct-capture path: BGRA stdin pipe at 30fps, 1s GOP.
/// Stdin is `pipe:0` (not a fifo) because the host binary feeds frames through
/// a tokio io::copy pump rather than the persistent-writer fifo trick used by
/// the recordVideo path.
fn spawn_encoder_direct(dir: &Path, w: u32, h: u32) -> Result<Child> {
    let seg_filename = dir.join("seg_%03d.ts");
    let playlist = dir.join("index.m3u8");
    Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "bgra"])
        .args([
            "-s",
            &format!("{w}x{h}"),
            "-framerate",
            "30",
            "-i",
            "pipe:0",
        ])
        .args([
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            "-g",
            "30",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "hls",
            "-hls_time",
            "1",
            "-hls_list_size",
            "12",
            "-hls_segment_type",
            "mpegts",
            "-hls_flags",
            "delete_segments+independent_segments",
            "-hls_segment_filename",
        ])
        .arg(&seg_filename)
        .arg(&playlist)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("spawn direct encoder ffmpeg")))
}

pub(super) fn spawn_encoder(fifo: &Path, dir: &Path, w: u32, h: u32) -> Result<Child> {
    let seg_filename = dir.join("seg_%03d.ts");
    let playlist = dir.join("index.m3u8");
    Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p"])
        .args(["-s", &format!("{w}x{h}"), "-framerate", &FPS.to_string()])
        .arg("-i")
        .arg(fifo)
        .args([
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-tune",
            "zerolatency",
            // 1s GOP (15 frames @ 15fps) so every 1s HLS segment can open
            // on a keyframe — a 2s GOP forces the segmenter to 2s anyway.
            "-g",
            "15",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "hls",
            "-hls_time",
            "1",
            "-hls_list_size",
            "12",
            "-hls_segment_type",
            "mpegts",
            "-hls_flags",
            "delete_segments+independent_segments",
            "-hls_segment_filename",
        ])
        .arg(&seg_filename)
        .arg(&playlist)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Internal(anyhow::Error::new(e).context("spawn encoder ffmpeg")))
}
