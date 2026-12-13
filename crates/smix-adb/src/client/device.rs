use crate::*;

impl AdbClient {
    /// `adb -s <serial> shell screencap -p` — capture device screen as PNG.
    /// Returns raw PNG bytes via stdout.
    pub async fn screenshot(&self, serial: &str) -> Result<Vec<u8>, AdbError> {
        let mut cmd = self.cmd();
        cmd.args(["-s", serial, "shell", "screencap", "-p"]);
        let output = cmd.output().await.map_err(AdbError::from)?;
        if !output.status.success() {
            return Err(AdbError::NonZeroExit {
                subcommand: "shell screencap -p".into(),
                serial: Some(serial.to_string()),
                code: output.status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(output.stdout)
    }

    /// `adb -s <serial> reverse tcp:<device> tcp:<host>` — let the
    /// device reach a port on this machine.
    ///
    /// The mirror of [`Self::forward`], and the direction an app under
    /// test needs: a service running here becomes reachable from the
    /// device at `127.0.0.1:<device_port>`. It is state in the adb
    /// server rather than a process — it outlives the command that sets
    /// it, and lasts until removed or until the device goes away.
    pub async fn reverse(
        &self,
        serial: &str,
        device_port: u16,
        host_port: u16,
    ) -> Result<(), AdbError> {
        let argv = reverse_argv(device_port, host_port);
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        self.run_capture(Some(serial), &argv[0], &args).await?;
        Ok(())
    }

    /// `adb -s <serial> reverse --remove tcp:<device>` — close one.
    pub async fn unreverse(&self, serial: &str, device_port: u16) -> Result<(), AdbError> {
        let argv = unreverse_argv(device_port);
        let args: Vec<&str> = argv[1..].iter().map(String::as_str).collect();
        self.run_capture(Some(serial), &argv[0], &args).await?;
        Ok(())
    }

    /// `adb -s <serial> reverse --list` — the pairs open on this device.
    pub async fn reverse_list(&self, serial: &str) -> Result<Vec<(u16, u16)>, AdbError> {
        let (stdout, _) = self
            .run_capture(Some(serial), "reverse", &["--list"])
            .await?;
        parse_reverse_list(&stdout).map_err(|line| AdbError::Malformed {
            subcommand: "reverse --list".into(),
            detail: format!("the line {line:?} is not `<transport> tcp:<device> tcp:<host>`"),
        })
    }

    /// `adb -s <serial> forward tcp:<host> tcp:<device>` — set up port
    /// forwarding from host loopback to device port.
    pub async fn forward(
        &self,
        serial: &str,
        host_port: u16,
        device_port: u16,
    ) -> Result<(), AdbError> {
        let [host, dev] = crate::forwarding::endpoints(host_port, device_port);
        self.run_capture(Some(serial), "forward", &[&host, &dev])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> forward --remove tcp:<host>` — remove a forward.
    pub async fn unforward(&self, serial: &str, host_port: u16) -> Result<(), AdbError> {
        let host = format!("tcp:{host_port}");
        self.run_capture(Some(serial), "forward", &["--remove", &host])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> shell <cmd...>` — generic shell exec, returns stdout.
    ///
    /// Runs *on the device*. For the emulator console — `geo`, `sms`,
    /// `rotate` and friends — use [`Self::emu`]: those are adb's own
    /// subcommands, and asking the device's shell for them finds nothing.
    pub async fn shell(&self, serial: &str, cmd: &[&str]) -> Result<String, AdbError> {
        let (stdout, _) = self.run_capture(Some(serial), "shell", cmd).await?;
        Ok(stdout)
    }

    /// `adb -s <serial> emu <cmd...>` — the emulator console, returns stdout.
    ///
    /// A different channel from [`Self::shell`]. `adb shell emu geo fix …`
    /// looks plausible but asks the device for a program named `emu` — it
    /// answers `sh: emu: inaccessible or not found` and exits 127.
    /// `setLocation` shipped that way, so it always failed.
    ///
    /// The console reports differently from the shell, and that is why this
    /// method exists rather than a call site. `adb shell` propagates the
    /// device command's exit status (measured: `shell 'exit 42'` → 42), but
    /// `adb emu` does **not** — it answers `OK`, or `KO: <reason>`, and exits
    /// 0 either way (measured: a bad argument gives
    /// `KO: argument 'x' is not a number`, exit 0). So the exit code carries
    /// nothing here and stdout carries everything; `KO` is translated into an
    /// error, because nobody downstream would think to look for it.
    ///
    /// Emulator-only, as the name says. A physical device has no console,
    /// which is no loss: smix is simulator-only by charter.
    pub async fn emu(&self, serial: &str, cmd: &[&str]) -> Result<String, AdbError> {
        let (stdout, _) = self.run_capture(Some(serial), "emu", cmd).await?;
        if stdout.trim_start().starts_with("KO") {
            return Err(AdbError::Malformed {
                subcommand: format!("emu {}", cmd.join(" ")),
                detail: stdout.trim().to_string(),
            });
        }
        Ok(stdout)
    }

    /// Set the emulator's GPS position. The console expects longitude first.
    pub async fn set_location(&self, serial: &str, lat: f64, lon: f64) -> Result<(), AdbError> {
        self.emu(serial, &["geo", "fix", &lon.to_string(), &lat.to_string()])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> shell input keyevent KEYCODE_WAKEUP`.
    ///
    /// Turns the screen on. It does **not** dismiss the keyguard: on a
    /// device with a passcode the screen lights and the lock stays.
    pub async fn wake(&self, serial: &str) -> Result<(), AdbError> {
        self.run_capture(
            Some(serial),
            "shell",
            &["input", "keyevent", "KEYCODE_WAKEUP"],
        )
        .await?;
        Ok(())
    }

    /// Ask Android to turn the screen off.
    pub async fn sleep_screen(&self, serial: &str) -> Result<(), AdbError> {
        self.shell(serial, &["input", "keyevent", "KEYCODE_SLEEP"])
            .await?;
        Ok(())
    }

    /// Whether Android has disabled its lock screen.
    pub async fn lock_screen_disabled(&self, serial: &str) -> Result<bool, AdbError> {
        let answer = self
            .shell(serial, &["locksettings", "get-disabled"])
            .await?;
        match answer.trim() {
            "true" => Ok(true),
            "false" => Ok(false),
            other => Err(AdbError::Malformed {
                subcommand: "shell locksettings get-disabled".into(),
                detail: format!("{serial}: expected true or false, got {other:?}"),
            }),
        }
    }

    /// `adb -s <serial> shell dumpsys power` read for `mWakefulness=`.
    pub async fn wakefulness(&self, serial: &str) -> Result<Option<Wakefulness>, AdbError> {
        let dump = self.shell(serial, &["dumpsys", "power"]).await?;
        Ok(parse_wakefulness(&dump))
    }

    /// `adb -s <serial> shell svc power stayon <true|false>`.
    pub async fn set_stay_awake(&self, serial: &str, on: bool) -> Result<(), AdbError> {
        let value = if on { "true" } else { "false" };
        self.run_capture(Some(serial), "shell", &["svc", "power", "stayon", value])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> shell settings get global stay_on_while_plugged_in`.
    pub async fn stay_awake(&self, serial: &str) -> Result<Option<bool>, AdbError> {
        let out = self
            .shell(
                serial,
                &["settings", "get", "global", "stay_on_while_plugged_in"],
            )
            .await?;
        Ok(parse_stay_awake(&out))
    }

    /// `adb -s <serial> shell dumpsys activity activities`, read for the
    /// resumed activity.
    pub async fn resumed_activity(
        &self,
        serial: &str,
    ) -> Result<Option<(String, String)>, AdbError> {
        let dump = self
            .shell(serial, &["dumpsys", "activity", "activities"])
            .await?;
        Ok(parse_resumed_activity(&dump))
    }

    /// Read what the activity manager says about its resumed activity.
    pub async fn resumed(&self, serial: &str) -> Result<Resumed, AdbError> {
        let dump = self
            .shell(serial, &["dumpsys", "activity", "activities"])
            .await?;
        Ok(parse_resumed(&dump))
    }

    /// `adb -s <serial> logcat -b crash -d -v threadtime`.
    ///
    /// `-v threadtime` is pinned rather than left to the device's
    /// default: the parser reads a fixed column layout, and a buffer
    /// formatted some other way would parse to nothing while looking
    /// exactly like a device that has not crashed.
    pub async fn crash_buffer(&self, serial: &str) -> Result<Vec<CrashReport>, AdbError> {
        let (stdout, _) = self
            .run_capture(
                Some(serial),
                "logcat",
                &["-b", "crash", "-d", "-v", "threadtime"],
            )
            .await?;
        Ok(parse_crash_buffer(&stdout))
    }

    /// `adb -s <serial> shell pm clear <pkg>` — wipe the app's data.
    ///
    /// Measured: this also reverts the package's runtime permissions to
    /// their default. There is no host-side way to wipe the data alone, so
    /// a caller who wants only the files loses the grants with them.
    pub async fn pm_clear(&self, serial: &str, package: &str) -> Result<(), AdbError> {
        // `pm clear` reports failure in its output, not its exit code.
        let (stdout, _) = self
            .run_capture(Some(serial), "shell", &["pm", "clear", package])
            .await?;
        if stdout.trim().starts_with("Success") {
            Ok(())
        } else {
            Err(AdbError::Malformed {
                subcommand: format!("shell pm clear {package}"),
                detail: stdout.trim().to_string(),
            })
        }
    }
}
