use super::*;

#[async_trait]
impl DeviceControl for AndroidDeviceControl {
    fn platform(&self) -> Platform {
        Platform::Android
    }

    async fn take_launch_note(&self, serial: &str) -> Option<String> {
        self.launch_notes.lock().await.remove(serial)
    }

    // === Lifecycle ===

    async fn launch(&self, serial: &str, bundle_id: &str) -> Result<u32, DeviceControlError> {
        let activity = self.entry_point(serial, bundle_id).await?;
        self.launch_until_drawn(serial, bundle_id, &activity, &[])
            .await
    }

    async fn launch_with_args(
        &self,
        serial: &str,
        bundle_id: &str,
        args: &[String],
        activity: Option<&str>,
    ) -> Result<u32, DeviceControlError> {
        let extras: Vec<(String, String)> = args
            .chunks(2)
            .filter_map(|chunk| {
                if chunk.len() == 2 {
                    Some((chunk[0].clone(), chunk[1].clone()))
                } else {
                    None
                }
            })
            .collect();
        let extra_refs: Vec<(&str, &str)> = extras
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let activity = match activity {
            Some(a) => a.to_string(),
            None => self.entry_point(serial, bundle_id).await?,
        };
        self.launch_until_drawn(serial, bundle_id, &activity, &extra_refs)
            .await
    }

    /// `true` zeroes the scales for this process and records what they
    /// were, if no other run already holds them; `false` leaves, and the
    /// last run to leave puts them back exactly as recorded — a value
    /// verbatim, a key the device never had deleted. See
    /// `crate::android_animations`.
    async fn set_animations_quiet(
        &self,
        serial: &str,
        quiet: bool,
    ) -> Result<(), DeviceControlError> {
        if quiet {
            crate::android_animations::hold(&self.client, serial).await
        } else {
            crate::android_animations::release(&self.client, serial).await
        }
    }

    async fn terminate(&self, serial: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.client
            .force_stop(serial, bundle_id)
            .await
            .map_err(|e| adb_to_simctl_err(e, "shell am force-stop"))
    }

    async fn install(&self, serial: &str, app_path: &str) -> Result<(), DeviceControlError> {
        self.client
            .install(serial, Path::new(app_path))
            .await
            .map_err(|e| adb_to_simctl_err(e, "install"))
    }

    async fn uninstall(&self, serial: &str, bundle_id: &str) -> Result<(), DeviceControlError> {
        self.client
            .uninstall(serial, bundle_id)
            .await
            .map_err(|e| adb_to_simctl_err(e, "uninstall"))
    }

    async fn keychain_reset(&self, serial: &str) -> Result<(), DeviceControlError> {
        // This used to return Ok(()) and call itself a no-op "matching the
        // expectation that Android silently no-ops rather than crashing".
        // A flow that clears the keychain does it so the next step meets a
        // signed-out app; succeeding without doing it hands that step a
        // logged-in one and blames the step.
        Err(refused_here("keychain_reset", android_kind(serial)))
    }

    async fn privacy_reset_all(
        &self,
        serial: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        // `pm reset-permissions` reverts every app on the device, including
        // whatever the runner was granted to do its job, so the grants are
        // read back and dropped one at a time.
        let granted = self
            .client
            .runtime_permissions_granted(serial, bundle_id)
            .await
            .map_err(|e| adb_to_simctl_err(e, "shell dumpsys package"))?;
        for permission in granted {
            self.client
                .pm_revoke(serial, bundle_id, &permission)
                .await
                .map_err(|e| adb_to_simctl_err(e, "shell pm revoke"))?;
        }
        Ok(())
    }

    async fn clear_app_sandbox(
        &self,
        serial: &str,
        bundle_id: &str,
    ) -> Result<(), DeviceControlError> {
        // App data is app-private, so the host's only way in is `pm clear`,
        // which also reverts the runtime permissions. iOS can wipe the
        // sandbox and leave privacy alone; here the two come together, and
        // the launch-fresh plan resets privacy anyway.
        self.client
            .pm_clear(serial, bundle_id)
            .await
            .map_err(|e| adb_to_simctl_err(e, "shell pm clear"))
    }

    // === Lifecycle ancillary ===

    async fn open_url(&self, serial: &str, url: &str) -> Result<(), DeviceControlError> {
        self.client
            .shell(
                serial,
                // quoted for the device's shell, which ends the command at
                // an unquoted `&` and dropped every parameter after the first
                &[
                    "am",
                    "start",
                    "-a",
                    "android.intent.action.VIEW",
                    "-d",
                    &shell_quoted(url),
                ],
            )
            .await
            .map(|_| ())
            .map_err(|e| adb_to_simctl_err(e, "shell am start -a VIEW"))
    }

    async fn send_push(
        &self,
        serial: &str,
        bundle_id: &str,
        apns: &str,
    ) -> Result<(), DeviceControlError> {
        crate::android_push::send(&self.client, serial, bundle_id, apns).await
    }

    async fn screenshot(&self, serial: &str) -> Result<Vec<u8>, DeviceControlError> {
        self.client
            .screenshot(serial)
            .await
            .map_err(|e| adb_to_simctl_err(e, "shell screencap"))
    }

    // === Clipboard / Media / Location ===

    // The clipboard is out of reach on Android, and not for want of wiring.
    //
    // Since Android 10 ClipboardService serves only the focused app
    // (SDK 33: "Denying clipboard access to dev.smix.runner.test,
    // application is not in focus"), and a focused runner could not drive
    // the app under test. The READ_CLIPBOARD app-op does not lift it, and
    // `cmd clipboard` has no shell implementation. iOS gets this from the
    // host through `simctl pasteboard`; the emulator has no counterpart.
    async fn pasteboard_set(&self, serial: &str, _text: &str) -> Result<(), DeviceControlError> {
        Err(refused_here("pasteboard_set", android_kind(serial)))
    }

    async fn pasteboard_get(&self, serial: &str) -> Result<String, DeviceControlError> {
        Err(refused_here("pasteboard_get", android_kind(serial)))
    }

    async fn add_media(&self, serial: &str, paths: &[String]) -> Result<(), DeviceControlError> {
        if paths.is_empty() {
            return Err(DeviceControlError::Malformed {
                subcommand: "add_media".into(),
                detail: "no paths supplied".into(),
            });
        }
        for p in paths {
            let local = Path::new(p);
            let name = local.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
                DeviceControlError::Malformed {
                    subcommand: "add_media".into(),
                    detail: format!("path has no file name: {p}"),
                }
            })?;
            let remote = format!("/sdcard/Pictures/{name}");
            self.client
                .push(serial, local, &remote)
                .await
                .map_err(|e| adb_to_simctl_err(e, "push"))?;
            // Landing the bytes is not enough: MediaStore indexes the gallery,
            // and an unindexed file is invisible to the app under test. The
            // scan broadcast is what makes it show up.
            self.client
                .broadcast(
                    serial,
                    "android.intent.action.MEDIA_SCANNER_SCAN_FILE",
                    Some(&format!("file://{remote}")),
                )
                .await
                .map_err(|e| adb_to_simctl_err(e, "media scan"))?;
        }
        Ok(())
    }

    async fn location_set(
        &self,
        serial: &str,
        lat: f64,
        lon: f64,
    ) -> Result<(), DeviceControlError> {
        self.location_set_inner(serial, lat, lon).await
    }

    async fn location_start(
        &self,
        serial: &str,
        points: &[(f64, f64)],
        speed_mps: Option<f64>,
    ) -> Result<(), DeviceControlError> {
        self.location_start_inner(serial, points, speed_mps).await
    }

    async fn location_clear(&self, _serial: &str) -> Result<(), DeviceControlError> {
        self.location_clear_inner(_serial).await
    }

    // === Permissions ===

    async fn set_permission(
        &self,
        serial: &str,
        bundle_id: &str,
        permission: Permission,
        action: PermissionAction,
    ) -> Result<(), DeviceControlError> {
        let Some(android_perm) = permission.to_android() else {
            // iOS-only permission on Android → no-op (cross-platform yaml
            // friendly; matches IosDeviceControl behavior for Storage on iOS).
            return Ok(());
        };
        crate::android_permission::set(&self.client, serial, bundle_id, android_perm, action).await
    }

    // === Recording ===

    /// Start `adb shell screenrecord`.
    ///
    /// Unlike iOS, the recorder runs on the device and writes there, so the
    /// file only reaches `output_path` when [`Self::stop_recording`] pulls it.
    ///
    /// Android caps this at **180 seconds** — `screenrecord --time-limit`
    /// documents 180 as "Default / maximum", a ceiling rather than a default
    /// that can be raised. `simctl recordVideo` has no such limit. Past the
    /// cap the recorder exits on its own, and stop_recording pulls whatever
    /// it managed to write.
    async fn start_recording(
        &self,
        serial: &str,
        output_path: &Path,
    ) -> Result<(), DeviceControlError> {
        self.start_recording_inner(serial, output_path).await
    }

    async fn reverse_port(
        &self,
        serial: &str,
        device_port: u16,
        host_port: u16,
    ) -> Result<(), DeviceControlError> {
        self.client
            .reverse(serial, device_port, host_port)
            .await
            .map_err(|e| adb_to_simctl_err(e, "reverse"))
    }

    async fn reverse_port_remove(
        &self,
        serial: &str,
        device_port: u16,
    ) -> Result<(), DeviceControlError> {
        self.client
            .unreverse(serial, device_port)
            .await
            .map_err(|e| adb_to_simctl_err(e, "reverse --remove"))
    }

    /// Send `KEYCODE_WAKEUP`, then read the power manager until it says
    /// the device is awake.
    ///
    /// The keyevent's exit status says the event was injected, which is
    /// a different claim from the screen being on — the same distinction
    /// `/back` was answering the wrong side of until 10.2. One look
    /// straight after is not enough either: the transition takes a frame
    /// or two, so this polls to a budget and reports what it last read
    /// when the budget runs out.
    async fn wake(&self, serial: &str) -> Result<(), DeviceControlError> {
        use smix_adb::Wakefulness;

        self.client
            .wake(serial)
            .await
            .map_err(|e| adb_to_simctl_err(e, "input keyevent KEYCODE_WAKEUP"))?;
        let budget = smix_driver::poll::Budget::new(WAKE_BUDGET);
        let mut last;
        loop {
            let look = budget.look();
            last = self
                .client
                .wakefulness(serial)
                .await
                .map_err(|e| adb_to_simctl_err(e, "dumpsys power"))?;
            if last == Some(Wakefulness::Awake) {
                return Ok(());
            }
            if budget.spent_by(look) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        Err(DeviceControlError::non_zero_exit(
            "wake",
            -1,
            format!(
                "the screen did not come on within {:?}: dumpsys power last said {}",
                WAKE_BUDGET,
                match last {
                    Some(w) => format!("mWakefulness={w:?}"),
                    // Not the same as asleep, and saying so keeps a
                    // caller from hunting a power problem that is
                    // really a dump this could not read.
                    None => "nothing it could read".to_string(),
                }
            ),
        ))
    }

    /// `svc power stayon`, then read the setting back and hold it
    /// against what was asked for.
    async fn lay_for_orientation(
        &self,
        serial: &str,
        orientation: smix_driver::Orientation,
    ) -> Result<(), DeviceControlError> {
        let kind = android_kind(serial);
        if kind != smix_simctl::registry::DeviceKind::Emulator {
            return Err(refused_here("lay_for_orientation", kind));
        }
        self.client
            .lay_for_turn(serial, orientation.quarter_turns())
            .await
            .map_err(|e| adb_to_simctl_err(e, "emu sensor set acceleration"))
    }

    async fn set_stay_awake(&self, serial: &str, on: bool) -> Result<(), DeviceControlError> {
        self.client
            .set_stay_awake(serial, on)
            .await
            .map_err(|e| adb_to_simctl_err(e, "svc power stayon"))?;
        let read_back =
            self.client.stay_awake(serial).await.map_err(|e| {
                adb_to_simctl_err(e, "settings get global stay_on_while_plugged_in")
            })?;
        if read_back == Some(on) {
            return Ok(());
        }
        Err(DeviceControlError::non_zero_exit(
            "set_stay_awake",
            -1,
            format!(
                "asked for stay-awake {on} and the device reads back {}",
                match read_back {
                    Some(v) => v.to_string(),
                    None => "a setting nobody has written".to_string(),
                }
            ),
        ))
    }

    async fn frontmost_app(&self, serial: &str) -> Result<Option<Frontmost>, DeviceControlError> {
        let resumed = self
            .client
            .resumed_activity(serial)
            .await
            .map_err(|e| adb_to_simctl_err(e, "dumpsys activity activities"))?;
        Ok(resumed.map(|(package, activity)| Frontmost { package, activity }))
    }

    async fn crash_reports(&self, serial: &str) -> Result<Vec<CrashReport>, DeviceControlError> {
        self.client
            .crash_buffer(serial)
            .await
            .map_err(|e| adb_to_simctl_err(e, "logcat -b crash"))
    }

    async fn stop_recording(&self) -> Result<(), DeviceControlError> {
        self.stop_recording_inner().await
    }
}
