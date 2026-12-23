use crate::*;

impl AdbClient {
    /// `adb -s <serial> emu avd name` — which AVD this emulator is running.
    ///
    /// A serial says which emulator is answering now; the AVD name says
    /// which one to start when none is. Registration is the moment both
    /// are knowable — it already refuses a serial adb cannot see — so
    /// that is where the pair gets written down.
    ///
    /// Ends at [`crate::AVD_NAME_BOUND`] with [`AdbError::TimedOut`]: a
    /// console that stops answering keeps adb waiting for as long as it
    /// stays silent.
    pub async fn avd_name(&self, serial: &str) -> Result<String, AdbError> {
        let asked = self.emu(serial, &["avd", "name"]);
        let said = tokio::time::timeout(crate::AVD_NAME_BOUND, asked)
            .await
            .map_err(|_| AdbError::TimedOut {
                subcommand: "emu avd name".to_string(),
                serial: Some(serial.to_string()),
                after: crate::AVD_NAME_BOUND,
            })??;
        Ok(parse_avd_name(&said))
    }

    /// `adb -s <serial> get-state` — what adb itself says of the device
    /// (`device`, `offline`, …), asked of the adb server and not of the
    /// emulator's console.
    pub async fn get_state(&self, serial: &str) -> Result<String, AdbError> {
        let (stdout, _) = self.run_capture(Some(serial), "get-state", &[]).await?;
        Ok(stdout.trim().to_string())
    }

    /// Console ports an emulator could be started on, best first. Pure.
    ///
    /// An emulator takes an even console port and the odd one above it for
    /// adb, from 5554 to 5682 — the range adb scans. A port is out when it
    /// or its partner is already answering for a device.
    ///
    /// Why a boot needs this at all: a serial is a port, and the port an
    /// AVD was registered on can be answering for somebody else's AVD the
    /// next time. On 2026-09-24 `sim-smix-android-01` was registered on
    /// 5554 and 5554 was a consumer's `qip-consumer-36`; `sim boot` refused
    /// rather than start ours anywhere else — the identity is the AVD
    /// name, and the port is just where it answers today.
    #[must_use]
    pub fn console_port_candidates(taken: &[u16]) -> Vec<u16> {
        (5554..=5682)
            .step_by(2)
            .filter(|p| !taken.contains(p) && !taken.contains(&(p + 1)))
            .collect()
    }

    /// Start an AVD, detached, and return once the process is away.
    ///
    /// Not through adb: adb talks to emulators that exist, and this is
    /// how one comes to exist. Detached on purpose — the emulator
    /// outlives the command that asked for it, which is the whole point
    /// of a device somebody else can then find in the ledger.
    /// `serial` is not decoration: `emulator-5560` *is* the console port
    /// 5560, and starting the AVD without saying so takes whatever port
    /// is free — 5554, usually. The first version of this omitted it and
    /// asked for one device while starting another, which is the exact
    /// confusion this whole line of work exists to end, committed by the
    /// code meant to end it.
    ///
    /// `console` is where the emulator's stdout and stderr go. It used to
    /// be `/dev/null`, which is why an emulator smix started and that then
    /// died left nothing behind to say why: no crash report, an empty
    /// crash database, and a console nobody kept.
    pub fn start_emulator_on(
        &self,
        avd: &str,
        serial: &str,
        console: &std::path::Path,
    ) -> Result<(), EmulatorStartError> {
        let port = console_port(serial)?;
        self.spawn_emulator(avd, Some(port), Some(console), BootFrom::Snapshot)
    }

    /// [`Self::start_emulator_on`], choosing whether the emulator resumes
    /// its Quick Boot snapshot or boots cold.
    ///
    /// # Errors
    ///
    /// As [`Self::start_emulator_on`].
    pub fn start_emulator_on_with(
        &self,
        avd: &str,
        serial: &str,
        console: &std::path::Path,
        boot: BootFrom,
    ) -> Result<(), EmulatorStartError> {
        let port = console_port(serial)?;
        self.spawn_emulator(avd, Some(port), Some(console), boot)
    }

    /// [`Self::start_emulator_on_with`] with no emulator window on the
    /// desktop: the device runs and is driven as usual, and the person at
    /// the machine keeps their screen.
    pub fn start_emulator_on_without_window(
        &self,
        avd: &str,
        serial: &str,
        console: &std::path::Path,
        boot: BootFrom,
    ) -> Result<(), EmulatorStartError> {
        let port = console_port(serial)?;
        self.spawn(avd, Some(port), Some(console), boot, false)
    }

    pub fn start_emulator(&self, avd: &str) -> Result<(), EmulatorStartError> {
        self.spawn_emulator(avd, None, None, BootFrom::Snapshot)
    }

    fn spawn_emulator(
        &self,
        avd: &str,
        port: Option<u16>,
        console: Option<&std::path::Path>,
        boot: BootFrom,
    ) -> Result<(), EmulatorStartError> {
        self.spawn(avd, port, console, boot, true)
    }

    fn spawn(
        &self,
        avd: &str,
        port: Option<u16>,
        console: Option<&std::path::Path>,
        boot: BootFrom,
        window: bool,
    ) -> Result<(), EmulatorStartError> {
        let home = sdk_root().ok_or(EmulatorStartError::NoSdk)?;
        let mut cmd = std::process::Command::new(home.join("emulator").join("emulator"));
        cmd.args(emulator_args(avd, port, boot));
        if !window {
            cmd.arg("-no-window");
        }
        let (out, err) = match console {
            Some(path) => {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(EmulatorStartError::from)?;
                }
                let file = std::fs::File::create(path).map_err(EmulatorStartError::from)?;
                let err = file.try_clone().map_err(EmulatorStartError::from)?;
                (
                    std::process::Stdio::from(file),
                    std::process::Stdio::from(err),
                )
            }
            None => (std::process::Stdio::null(), std::process::Stdio::null()),
        };
        // A process group of its own. As a plain child it shared the
        // caller's group, so a signal meant for the caller — Ctrl-C, a
        // test tier's deadline, a harness ending a command — reached the
        // launcher, which passed it on, and the headless qemu aborted in
        // its signal-time quit path: an "Android Emulator quit
        // unexpectedly" dialog on the owner's desktop (2026-09-25). The
        // emulator outlives `smix sim boot` by design and is stopped the
        // one way that lets it quit cleanly, `emu kill`.
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        cmd.stdin(std::process::Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(EmulatorStartError::from)?;
        Ok(())
    }

    /// `adb -s <serial> emu kill` — ask an emulator to stop.
    ///
    /// Whether this process *may* ask is decided before the call, by the
    /// ledger, not here: this is the mechanism and the ownership rule
    /// lives with the caller. Six smoke scripts in this repository call
    /// the same command against a hard-coded `emulator-5554` and stop
    /// whichever emulator happens to be on that port, which is the
    /// failure mode that rule exists to end.
    /// Waits up to a minute for it to quit — see
    /// [`stop_emulator_within`](Self::stop_emulator_within). The launcher
    /// itself gives qemu twenty seconds before killing it; a minute leaves
    /// room for a snapshot save on a loaded machine.
    pub async fn stop_emulator(&self, serial: &str) -> Result<(), AdbError> {
        self.stop_emulator_within(serial, std::time::Duration::from_secs(60))
            .await
    }

    /// [`stop_emulator`](Self::stop_emulator) with the wait named.
    ///
    /// Stopped means adb no longer lists the serial, in any state: an
    /// emulator on its way out shows as `offline` while it saves its
    /// snapshot and quits, and returning then let callers drop the boot
    /// row and move on under it.
    ///
    /// # Errors
    ///
    /// `emu kill` failing, or [`AdbError::StillListed`] when the serial is
    /// still listed after `within`.
    pub async fn stop_emulator_within(
        &self,
        serial: &str,
        within: std::time::Duration,
    ) -> Result<(), AdbError> {
        self.emu(serial, &["kill"]).await?;
        let deadline = wait::Deadline::after(within);
        loop {
            let look = deadline.look();
            if !self.serial_is_listed(serial).await? {
                return Ok(());
            }
            if deadline.passed_by(look) {
                return Err(AdbError::StillListed {
                    serial: serial.to_string(),
                    waited: within,
                });
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
}
