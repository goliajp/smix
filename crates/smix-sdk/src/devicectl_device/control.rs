use super::*;

#[async_trait]
impl DeviceControl for DevicectlClient {
    fn platform(&self) -> smix_driver::Platform {
        smix_driver::Platform::Ios
    }

    fn as_ios_simctl(&self) -> Option<&SimctlClient> {
        // Not a simulator. A caller reaching for simctl through this
        // would be reaching for a machine that is not there.
        None
    }

    // === The six that exist ==============================================

    async fn launch(&self, _udid: &str, bundle_id: &str) -> Result<u32, DeviceControlError> {
        let out = run(&self.argv(DevicectlVerb::Launch {
            bundle_id,
            args: &[],
        }))
        .await?;
        Ok(launched_pid(&out).unwrap_or(0))
    }

    async fn launch_with_args(
        &self,
        _udid: &str,
        bundle_id: &str,
        args: &[String],
        _activity: Option<&str>,
    ) -> Result<u32, DeviceControlError> {
        let out = run(&self.argv(DevicectlVerb::Launch { bundle_id, args })).await?;
        Ok(launched_pid(&out).unwrap_or(0))
    }

    async fn install(&self, _udid: &str, app_path: &str) -> Result<(), DeviceControlError> {
        run(&self.argv(DevicectlVerb::Install { app_path })).await?;
        Ok(())
    }

    async fn uninstall(&self, _udid: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        run(&self.argv(DevicectlVerb::Uninstall { bundle_id })).await?;
        Ok(())
    }

    async fn open_url(&self, _udid: &str, url: &str) -> Result<(), DeviceControlError> {
        // devicectl launches an app *on* a URL; there is no "open this
        // URL with whatever handles it". The bundle is required, and the
        // caller that has one should say so — this default targets Safari
        // because a bare URL on a phone is a web link often enough that
        // refusing outright would be unhelpful.
        run(&self.argv(DevicectlVerb::OpenUrl {
            bundle_id: "com.apple.mobilesafari",
            url,
        }))
        .await?;
        Ok(())
    }

    async fn terminate(&self, _udid: &str, _bundle_id: &str) -> Result<(), DeviceControlError> {
        // `devicectl` terminates by pid, not by bundle id, and finding
        // the pid needs a listing that only reports installed apps —
        // not running ones. The runner ends the app under test through
        // XCUIApplication, which is the path smix actually uses.
        Err(refused("terminate"))
    }

    // === The fifteen that do not ========================================

    async fn set_animations_quiet(
        &self,
        _id: &str,
        _quiet: bool,
    ) -> Result<(), DeviceControlError> {
        // Overridden precisely because the trait's default is `Ok(())`.
        //
        // On a simulator that default is harmless — the caller that does
        // not care gets a no-op. Here it would be the silent success
        // §9#1 forbids: the animations keep running, the flow starts
        // racing them, and the failures land somewhere else entirely.
        // A parity test in this file caught it, which is what that test
        // is for.
        Err(refused("set_animations_quiet"))
    }

    async fn keychain_reset(&self, _udid: &str) -> Result<(), DeviceControlError> {
        Err(refused("keychain_reset"))
    }

    async fn privacy_reset_all(
        &self,
        _udid: &str,
        _bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        Err(refused("privacy_reset_all"))
    }

    async fn clear_app_sandbox(
        &self,
        _udid: &str,
        _bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        Err(refused("clear_app_sandbox"))
    }

    async fn user_defaults_delete(
        &self,
        _udid: &str,
        _bundle_id: &str,
        _key: &str,
    ) -> Result<bool, DeviceControlError> {
        Err(refused("user_defaults_delete"))
    }

    async fn send_push(
        &self,
        _udid: &str,
        _bundle_id: &str,
        _payload_path: &str,
    ) -> Result<(), DeviceControlError> {
        Err(refused("send_push"))
    }

    async fn set_permission(
        &self,
        _udid: &str,
        _bundle_id: &str,
        _permission: Permission,
        _action: PermissionAction,
    ) -> Result<(), DeviceControlError> {
        Err(refused("set_permission"))
    }

    async fn pasteboard_set(&self, _udid: &str, text: &str) -> Result<(), DeviceControlError> {
        let (_, json) = capture_scratch("json");
        let fed = run_feeding(
            &self.argv(DevicectlVerb::PasteboardCopy {
                json_output: &json.to_string_lossy(),
            }),
            text.as_bytes(),
        )
        .await;
        // devicectl's account of the copy is not read; the file is only
        // there because `--json-output` keeps its prose off stdout.
        let _ = tokio::fs::remove_file(&json).await; // absent when devicectl failed before writing it
        fed.map(|_| ())
    }

    async fn pasteboard_get(&self, _udid: &str) -> Result<String, DeviceControlError> {
        let (_, json) = capture_scratch("json");
        let stdout = run_feeding(
            &self.argv(DevicectlVerb::PasteboardPaste {
                json_output: &json.to_string_lossy(),
            }),
            &[],
        )
        .await?;
        let said = tokio::fs::read_to_string(&json).await?;
        tokio::fs::remove_file(&json).await?;
        pasteboard_text(stdout, &said)
    }

    async fn add_media(&self, _udid: &str, _paths: &[String]) -> Result<(), DeviceControlError> {
        Err(refused("add_media"))
    }

    async fn location_set(
        &self,
        _udid: &str,
        lat: f64,
        lon: f64,
    ) -> Result<(), DeviceControlError> {
        let (_, json) = capture_scratch("json");
        run(&self.argv(DevicectlVerb::LocationCoordinate {
            latitude: lat,
            longitude: lon,
            json_output: &json.to_string_lossy(),
        }))
        .await?;
        let said = tokio::fs::read_to_string(&json).await?;
        tokio::fs::remove_file(&json).await?;
        location_echo_agrees(&said, lat, lon)
    }

    async fn location_start(
        &self,
        _udid: &str,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), DeviceControlError> {
        let route = route_file_json(points, speed_mps)?;
        let (route_file, json) = capture_scratch("route.json");
        tokio::fs::write(&route_file, route).await?;
        // Returns at once — measured at 0.18 s — and the device goes on
        // travelling, as `simctl location start` does.
        let ran = run(&self.argv(DevicectlVerb::LocationRoute {
            route_file: &route_file.to_string_lossy(),
            json_output: &json.to_string_lossy(),
        }))
        .await;
        tokio::fs::remove_file(&route_file).await?;
        ran?;
        let said = tokio::fs::read_to_string(&json).await?;
        tokio::fs::remove_file(&json).await?;
        route_echo_agrees(
            &said,
            points.len(),
            speed_mps.unwrap_or(ROUTE_DEFAULT_SPEED_MPS),
        )
    }

    async fn location_clear(&self, _udid: &str) -> Result<(), DeviceControlError> {
        let (_, json) = capture_scratch("json");
        run(&self.argv(DevicectlVerb::LocationClear {
            json_output: &json.to_string_lossy(),
        }))
        .await?;
        let said = tokio::fs::read_to_string(&json).await?;
        tokio::fs::remove_file(&json).await?;
        clear_echo_agrees(&said)
    }

    async fn start_recording(
        &self,
        _udid: &str,
        output_path: &Path,
    ) -> Result<(), DeviceControlError> {
        recording_destination(output_path)?;
        let mut slot = self.recording.lock().await;
        may_begin_recording(slot.is_some())?;
        recording_is_offered(&self.list_devices_json().await?, &self.udid)?;
        let (complaints, _) = capture_scratch("stderr");
        let stderr = std::fs::File::create(&complaints)?;
        // Spawned, not `run`: `run` waits for the exit, and this one does
        // not exit until `stop_recording` interrupts it.
        let child = tokio::process::Command::new("xcrun")
            .arg("devicectl")
            .args(self.argv(DevicectlVerb::ScreenRecord {
                destination: &output_path.to_string_lossy(),
            }))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(stderr)
            .spawn()?;
        let mut child = child;
        let mut said = tokio::io::BufReader::new(
            child
                .stdout
                .take()
                .expect("stdout was requested as a pipe two lines up"),
        );
        // Wait for the child to say it is recording — or to end, which
        // is how it says it will not.
        let started = tokio::time::timeout(RECORDING_START_TIMEOUT, async {
            use tokio::io::AsyncBufReadExt;
            let mut line = String::new();
            loop {
                line.clear();
                if said.read_line(&mut line).await? == 0 {
                    return Ok::<bool, std::io::Error>(false);
                }
                if says_recording_started(&line) {
                    return Ok(true);
                }
            }
        })
        .await;
        if !matches!(started, Ok(Ok(true))) {
            let _ = child.kill().await; // already gone in the ended case; ending it is the point in the timed-out one
            let complaint = tokio::fs::read_to_string(&complaints)
                .await
                .unwrap_or_default();
            let _ = tokio::fs::remove_file(&complaints).await; // scratch
            let why = match started {
                Err(_) => format!(
                    "devicectl did not say \"Recording started.\" within {} s",
                    RECORDING_START_TIMEOUT.as_secs()
                ),
                _ => "devicectl ended before it started recording".to_string(),
            };
            return Err(DeviceControlError::non_zero_exit(
                "start_recording",
                -1,
                format!(
                    "{why}. devicectl said: {}",
                    if complaint.trim().is_empty() {
                        "(nothing)"
                    } else {
                        complaint.trim()
                    }
                )
                .as_str(),
            ));
        }
        *slot = Some(DevicectlRecording {
            child,
            _said: said,
            path: output_path.to_path_buf(),
            complaints,
        });
        Ok(())
    }

    async fn reverse_port(
        &self,
        _udid: &str,
        _device_port: u16,
        _host_port: u16,
    ) -> Result<(), DeviceControlError> {
        Err(refused("reverse_port"))
    }

    async fn reverse_port_remove(
        &self,
        _udid: &str,
        _device_port: u16,
    ) -> Result<(), DeviceControlError> {
        Err(refused("reverse_port_remove"))
    }

    async fn wake(&self, _udid: &str) -> Result<(), DeviceControlError> {
        Err(refused("wake"))
    }

    async fn set_stay_awake(&self, _udid: &str, _on: bool) -> Result<(), DeviceControlError> {
        Err(refused("set_stay_awake"))
    }

    async fn lay_for_orientation(
        &self,
        _udid: &str,
        _orientation: smix_driver::Orientation,
    ) -> Result<(), DeviceControlError> {
        Err(refused("lay_for_orientation"))
    }

    async fn frontmost_app(&self, _udid: &str) -> Result<Option<Frontmost>, DeviceControlError> {
        Err(refused("frontmost_app"))
    }

    async fn crash_reports(&self, _udid: &str) -> Result<Vec<CrashReport>, DeviceControlError> {
        Err(refused("crash_reports"))
    }

    async fn stop_recording(&self) -> Result<(), DeviceControlError> {
        let mut rec = recording_to_end(self.recording.lock().await.take())?;
        // SIGINT, not kill: the encoder writes the movie's trailer when it
        // is interrupted, and a killed recording is a file no player
        // opens. Dropping the child would be the same loss.
        if let Some(pid) = rec.child.id() {
            // SAFETY: `libc::kill` is a thin POSIX wrapper. The pid belongs
            // to the `Child` held in `rec`, which has not been waited on,
            // so it cannot have been recycled; SIGINT is signal-safe.
            unsafe { libc::kill(pid as i32, libc::SIGINT) };
        }
        let status = rec.child.wait().await?;
        let said = tokio::fs::read_to_string(&rec.complaints)
            .await
            .unwrap_or_default();
        let _ = tokio::fs::remove_file(&rec.complaints).await; // scratch; nothing to report if it is gone
        let written = tokio::fs::metadata(&rec.path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        if written == 0 {
            return Err(DeviceControlError::non_zero_exit(
                "stop_recording",
                status.code().unwrap_or(-1),
                format!(
                    "the recording ended and {} is empty or absent. devicectl said: {}",
                    rec.path.display(),
                    if said.trim().is_empty() {
                        "(nothing)"
                    } else {
                        said.trim()
                    }
                )
                .as_str(),
            ));
        }
        Ok(())
    }

    async fn screenshot(&self, _udid: &str) -> Result<Vec<u8>, DeviceControlError> {
        // devicectl writes a file and reports it in JSON; the trait
        // hands back bytes. So: two scratch paths, one call, read, clean
        // up — on the error paths too, since a failed capture can still
        // have left a file behind.
        let (image, report) = capture_scratch("png");
        let outcome = async {
            run(&self.argv(DevicectlVerb::Screenshot {
                destination: &image.to_string_lossy(),
                json_output: &report.to_string_lossy(),
            }))
            .await?;
            parse_screenshot_result(&tokio::fs::read_to_string(&report).await?)?;
            Ok(tokio::fs::read(&image).await?)
        }
        .await;
        let _ = tokio::fs::remove_file(&image).await; // absent on the error paths; nothing to report
        let _ = tokio::fs::remove_file(&report).await; // same
        outcome
    }

    async fn capture_bgra(
        &self,
        _udid: &str,
    ) -> Result<smix_simctl::surface_capture::CapturedFrame, DeviceControlError> {
        Err(refused("capture_bgra"))
    }
}
