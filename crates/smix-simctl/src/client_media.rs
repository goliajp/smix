use super::*;

/// as a test-visible helper so the URL-preservation contract is
/// unit-testable without invoking `xcrun`.
#[doc(hidden)]
pub fn openurl_argv(udid: &str, url: &str) -> [String; 3] {
    ["openurl".to_string(), udid.to_string(), url.to_string()]
}

impl SimctlClient {
    /// `xcrun simctl push <udid> <bundle-id> <apns-json-path>`.
    /// Deliver an APNS payload to a sim-installed app. The payload file is
    /// a JSON document whose top-level dictionary mirrors what an APNS
    /// provider would send; `aps.alert.body` / `aps.alert.title` surface
    /// as banner content and reach the app's
    /// `UNUserNotificationCenterDelegate`.
    pub async fn send_push(
        &self,
        udid: &str,
        bundle_id: &str,
        apns_json_path: &str,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["push", udid, bundle_id, apns_json_path]).await?;
        Ok(())
    }

    /// `xcrun simctl ui <udid> appearance <light|dark>` — set UI appearance.
    pub async fn set_appearance(
        &self,
        udid: &str,
        mode: Appearance,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["ui", udid, "appearance", mode.as_str()]).await?;
        Ok(())
    }

    /// `xcrun simctl privacy <udid> grant <perm> <bundle-id>`.
    pub async fn grant_permission(
        &self,
        udid: &str,
        permission: SimctlPermission,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["privacy", udid, "grant", permission.as_str(), bundle_id]).await?;
        Ok(())
    }

    /// `xcrun simctl privacy <udid> revoke <perm> <bundle-id>` — explicitly
    /// deny the permission. Mirrors maestro yaml `permissions: { x: deny }`
    /// (the reverse of `grant`). Distinct from `reset`, which returns the
    /// permission to "not determined".
    pub async fn revoke_permission(
        &self,
        udid: &str,
        permission: SimctlPermission,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["privacy", udid, "revoke", permission.as_str(), bundle_id]).await?;
        Ok(())
    }

    /// `xcrun simctl location <udid> set <lat>,<lng>` — set sim location
    /// to a fixed point. Mirrors maestro `setLocation`.
    pub async fn location_set(
        &self,
        udid: &str,
        latitude: f64,
        longitude: f64,
    ) -> Result<(), DeviceControlError> {
        let coord = format!("{latitude},{longitude}");
        simctl_run(&["location", udid, "set", &coord]).await?;
        Ok(())
    }

    /// `xcrun simctl location <udid> start [--speed=<m/s>] <waypoints>`
    /// — interpolate sim location along waypoints. Fire-and-return: simctl
    /// injects scenario and returns; sim continues interpolation in background.
    /// Mirrors maestro `travel`.
    pub async fn location_start(
        &self,
        udid: &str,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), DeviceControlError> {
        if points.len() < 2 {
            return Err(DeviceControlError::Malformed {
                subcommand: "location-start".into(),
                detail: format!("requires ≥2 waypoints, got {}", points.len()),
            });
        }
        let mut args: Vec<String> = vec!["location".into(), udid.into(), "start".into()];
        if let Some(s) = speed_mps {
            args.push(format!("--speed={s}"));
        }
        for (lat, lng) in points {
            args.push(format!("{lat},{lng}"));
        }
        let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
        simctl_run(&args_ref).await?;
        Ok(())
    }

    /// `xcrun simctl location <udid> clear` — reset active location
    /// scenario.
    pub async fn location_clear(&self, udid: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["location", udid, "clear"]).await?;
        Ok(())
    }

    /// `xcrun simctl addmedia <udid> <path>...` — add photos / videos /
    /// contacts to sim library. Mirrors maestro `addMedia` (scalar or
    /// array form already flattened on adapter side).
    pub async fn add_media(&self, udid: &str, paths: &[String]) -> Result<(), DeviceControlError> {
        if paths.is_empty() {
            return Err(DeviceControlError::Malformed {
                subcommand: "addmedia".into(),
                detail: "no paths supplied".into(),
            });
        }
        let mut args: Vec<&str> = vec!["addmedia", udid];
        for p in paths {
            args.push(p.as_str());
        }
        simctl_run(&args).await?;
        Ok(())
    }

    /// Start recording sim display to `path`. Spawns
    /// `xcrun simctl io <udid> recordVideo <path>` as a long-running child;
    /// returns handle immediately. Caller must pair with
    /// [`Self::record_video_stop`] for clean SIGINT-and-wait shutdown —
    /// dropping the handle would SIGKILL via tokio + lose mp4 trailer.
    pub async fn record_video_start(
        &self,
        udid: &str,
        path: &str,
    ) -> Result<RecordingHandle, DeviceControlError> {
        // Log to a file beside the video, not to pipes.
        //
        // Piped output with nobody reading it is a trap that only springs
        // once the recording has to outlive the process that started it:
        // when that process exits, the read ends close, and the next line
        // `simctl` writes kills it with SIGPIPE. The recording then stops
        // silently, seconds after being reported as started, leaving a
        // zero-byte file — which is exactly what `smix record start`
        // produced before this changed.
        //
        // A file also keeps `simctl`'s own diagnostics ("No display
        // specified…", "Recording started") somewhere a person can read
        // them, which a discarded pipe did not.
        let state = self
            .list_devices()
            .await?
            .into_iter()
            .find(|d| d.udid.eq_ignore_ascii_case(udid))
            .map(|d| d.state);
        recording_may_start(udid, state.as_deref())?;
        let log_path = format!("{path}.log");
        let log = std::fs::File::create(&log_path)?;
        let log_err = log.try_clone()?;
        let child = tokio::process::Command::new("xcrun")
            .args(["simctl", "io", udid, "recordVideo", path])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::from(log))
            .stderr(std::process::Stdio::from(log_err))
            .spawn()?;
        // brief settle for simctl to initialize encoder + open output file.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        Ok(RecordingHandle {
            child,
            path: path.to_string(),
            started_at: std::time::Instant::now(),
        })
    }

    /// Stop a recording via SIGINT + wait (≤10s). SIGINT lets simctl
    /// trap and flush the mp4 trailer; SIGKILL would corrupt output.
    /// Timeout escalates to SIGKILL with explicit error mentioning truncation.
    pub async fn record_video_stop(
        &self,
        mut handle: RecordingHandle,
    ) -> Result<(), DeviceControlError> {
        let pid = handle
            .child
            .id()
            .ok_or_else(|| DeviceControlError::Malformed {
                subcommand: "recordVideo-stop".into(),
                detail: "child already reaped".into(),
            })?;
        // SAFETY: libc::kill is a thin POSIX syscall wrapper; pid is owned by
        // this Child instance (no race) and SIGINT is signal-safe.
        let rc = unsafe { libc::kill(pid as i32, libc::SIGINT) };
        if rc != 0 {
            return Err(DeviceControlError::Malformed {
                subcommand: "recordVideo-stop".into(),
                detail: format!(
                    "kill SIGINT failed: errno={}",
                    std::io::Error::last_os_error()
                ),
            });
        }
        let wait_result =
            tokio::time::timeout(std::time::Duration::from_secs(10), handle.child.wait()).await;
        match wait_result {
            Ok(Ok(_status)) => Ok(()),
            Ok(Err(e)) => Err(DeviceControlError::Malformed {
                subcommand: "recordVideo-stop".into(),
                detail: format!("wait failed: {e}"),
            }),
            Err(_timeout) => {
                let _ = handle.child.kill().await;
                Err(DeviceControlError::Malformed {
                    subcommand: "recordVideo-stop".into(),
                    detail: "SIGINT timeout (10s) — escalated SIGKILL; output mp4 likely truncated. Inspect simctl recordVideo stderr.".into(),
                })
            }
        }
    }

    /// `xcrun simctl privacy <udid> reset <perm> <bundle-id>` — return the
    /// permission to "not determined" so the next request re-prompts.
    /// May terminate a running instance of the target app (Apple
    /// behavior) — call before launch, not mid-flow.
    pub async fn reset_permission(
        &self,
        udid: &str,
        permission: SimctlPermission,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        simctl_run(&["privacy", udid, "reset", permission.as_str(), bundle_id]).await?;
        Ok(())
    }

    /// `xcrun simctl keychain <udid> reset` — clear all keychain entries.
    pub async fn keychain_reset(&self, udid: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["keychain", udid, "reset"]).await?;
        Ok(())
    }

    /// `xcrun simctl pbpaste <udid>` — read clipboard contents.
    pub async fn pasteboard_get(&self, udid: &str) -> Result<String, DeviceControlError> {
        simctl_run(&["pbpaste", udid]).await
    }

    /// `xcrun simctl pbcopy <udid>` — write clipboard contents (via piped stdin).
    pub async fn pasteboard_set(&self, udid: &str, text: &str) -> Result<(), DeviceControlError> {
        // pbcopy reads stdin — we pipe via shell echo for simplicity.
        // Long-term: spawn with stdin pipe.
        use tokio::io::AsyncWriteExt;
        let mut cmd = Command::new("xcrun");
        cmd.arg("simctl").arg("pbcopy").arg(udid);
        cmd.stdin(std::process::Stdio::piped());
        let mut child = cmd.spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes()).await?;
            drop(stdin); // close stdin so pbcopy returns
        }
        let status = child.wait().await?;
        if !status.success() {
            return Err(DeviceControlError::NonZeroExit {
                subcommand: "pbcopy".into(),
                argv: vec!["pbcopy".to_string()],
                code: status.code().unwrap_or(-1),
                stderr: String::new(),
                wall_ms: 0,
            });
        }
        Ok(())
    }

    /// Read back the Reduce Motion accessibility setting.
    ///
    /// `Ok(None)` when the key was never written, which `defaults read`
    /// reports by exiting non-zero. Absent is not off and not on — it
    /// is the device having no opinion, and a caller that wanted the
    /// setting established has to treat it as a failure to establish.
    pub async fn reduce_motion(&self, udid: &str) -> Result<Option<String>, DeviceControlError> {
        match self
            .spawn_defaults(
                udid,
                &[
                    "read",
                    "com.apple.UIKit",
                    "UIAccessibilityReduceMotionEnabled",
                ],
            )
            .await
        {
            Ok(s) => Ok(Some(s.trim().to_string())),
            Err(DeviceControlError::NonZeroExit { ref stderr, .. })
                if defaults_key_is_absent(stderr) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Toggle "Reduce Motion" accessibility setting via `defaults write`.
    pub async fn set_reduce_motion(
        &self,
        udid: &str,
        enabled: bool,
    ) -> Result<(), DeviceControlError> {
        // `true`/`false`, not `1`/`0`. `defaults` accepts
        // `-bool (true | false | yes | no)` and answers anything else
        // by printing its usage and exiting 255 — which is what this
        // did from the day it was written. It had no callers until the
        // animation switch, so nothing ever ran it.
        let val = if enabled { "true" } else { "false" };
        // Which spelling of `defaults` starts depends on the runtime; see
        // `DEFAULTS_PROGRAMS`.
        self.spawn_defaults(
            udid,
            &[
                "write",
                "com.apple.UIKit",
                "UIAccessibilityReduceMotionEnabled",
                "-bool",
                val,
            ],
        )
        .await?;
        Ok(())
    }

    /// `xcrun simctl io <udid> screenshot <tmpfile>` → raw PNG bytes,
    /// with a byte-level sRGB metadata splice if the produced PNG lacks
    /// an `sRGB` chunk.
    ///
    /// Goes through a temp file: current Xcode's `screenshot -` does not
    /// treat `-` as stdout — it writes a literal file named `-` in cwd
    /// and emits nothing on stdout (observed on Xcode/iOS 26.5).
    ///
    /// **Pixel-preservation invariant**: the returned bytes are
    /// byte-identical to whatever `simctl io screenshot` wrote to disk
    /// EXCEPT for one narrow case — if the PNG does not carry an
    /// `sRGB` ancillary chunk (observed on iOS 26.5 sub-builds
    /// mid-2026), a 13-byte `sRGB` chunk is spliced in immediately
    /// before the first `IDAT`. Pixel data (IDAT bytes) is never
    /// decoded or modified. See [`ensure_srgb_chunk`] for the exact
    /// splice operation.
    pub async fn screenshot(&self, udid: &str) -> Result<Vec<u8>, DeviceControlError> {
        match self.capture_frame(udid, true).await? {
            surface_capture::CapturedFrame::Png(bytes) => Ok(bytes),
            // want_png=true only ever produces a PNG (host ImageIO encode or
            // the simctl fallback). A raw frame here is a protocol violation.
            surface_capture::CapturedFrame::Bgra { .. } => Err(DeviceControlError::Malformed {
                subcommand: "screenshot".into(),
                detail: "capture returned raw BGRA for a PNG request".into(),
            }),
        }
    }

    /// Capture a frame preferring the fast raw-BGRA path.
    ///
    /// When the resident IOSurface host is available this returns
    /// [`CapturedFrame::Bgra`](surface_capture::CapturedFrame::Bgra) —
    /// ~0.3 ms per frame, no PNG encode. When the surface can't be resolved
    /// (sim not booted, framework layout change) it falls back to
    /// `xcrun simctl io screenshot` and returns
    /// [`CapturedFrame::Png`](surface_capture::CapturedFrame::Png). The
    /// pixels are correct either way; consumers that only need grayscale
    /// samples (diff-loop / dhash) skip the PNG encode+decode round-trip.
    ///
    /// Since smix 2.0.0.
    pub async fn capture_bgra(
        &self,
        udid: &str,
    ) -> Result<surface_capture::CapturedFrame, DeviceControlError> {
        self.capture_frame(udid, false).await
    }

    /// Drop the resident capture host for `udid`, if any. Call this whenever a
    /// lifecycle operation may have invalidated the framebuffer surface
    /// (shutdown / erase / reboot) so the next capture re-resolves cleanly.
    ///
    /// Since smix 2.0.0.
    pub async fn evict_capture_host(&self, udid: &str) {
        let host = { self.capture_hosts.lock().await.evict(udid) };
        if let Some(h) = host {
            h.shutdown().await;
        }
    }

    /// `xcrun simctl io <udid> screenshot <tmpfile>` → raw PNG bytes, paced +
    /// circuit-guarded, with the sRGB metadata splice. The correct-but-slow
    /// fallback for [`capture_frame`](Self::capture_frame).
    pub(crate) async fn screenshot_via_simctl(
        &self,
        udid: &str,
        display: Option<u32>,
    ) -> Result<Vec<u8>, DeviceControlError> {
        // Pace + circuit-check before invoking simctl.
        let wait = {
            let mut pacer = self
                .screenshot_pacer
                .lock()
                .expect("screenshot pacer mutex must not be poisoned");
            pacer
                .compute_wait()
                .map_err(|retry_after| DeviceControlError::CaptureBackpressure { retry_after })?
        };
        if !wait.is_zero() {
            sleep(wait).await;
        }

        let call_start = std::time::Instant::now();
        let tmp =
            std::env::temp_dir().join(format!("smix-screenshot-{udid}-{}.png", std::process::id()));
        let tmp_str = tmp.display().to_string();
        let display_arg = display.map(|id| format!("--display={id}"));
        let mut args = vec!["io", udid, "screenshot"];
        args.extend(display_arg.as_deref());
        args.push(&tmp_str);
        let result = simctl_capture(&args).await;
        let bytes = result.and_then(|_| {
            std::fs::read(&tmp).map_err(|e| DeviceControlError::Malformed {
                subcommand: "screenshot".into(),
                detail: format!("read {tmp_str}: {e}"),
            })
        });
        let _ = std::fs::remove_file(&tmp);

        let wall = call_start.elapsed();
        let failed = bytes.is_err();
        {
            let mut pacer = self
                .screenshot_pacer
                .lock()
                .expect("screenshot pacer mutex must not be poisoned");
            pacer.record(wall, failed);
        }

        let bytes = bytes?;
        if bytes.len() < 8 {
            return Err(DeviceControlError::Malformed {
                subcommand: "screenshot".into(),
                detail: format!("screenshot file too short: {} bytes", bytes.len()),
            });
        }
        Ok(ensure_srgb_chunk(bytes))
    }

    /// `xcrun simctl create <name> <device-type-id> <runtime-id>` → udid.
    pub async fn create_device(
        &self,
        name: &str,
        device_type: &str,
        runtime_id: &str,
    ) -> Result<String, DeviceControlError> {
        let out = simctl_run(&["create", name, device_type, runtime_id]).await?;
        Ok(out.trim().to_string())
    }

    /// `xcrun simctl delete <udid>` — delete a simulator device.
    pub async fn delete_device(&self, udid: &str) -> Result<(), DeviceControlError> {
        simctl_run(&["delete", udid]).await?;
        Ok(())
    }
}
