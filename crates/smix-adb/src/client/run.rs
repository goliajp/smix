use crate::not_up_yet::or_starting;
use crate::*;

/// The command as an error names it: `emu kill`, not `emu`.
fn as_run(subcommand: &str, args: &[&str]) -> String {
    let mut full = subcommand.to_string();
    for a in args {
        full.push(' ');
        full.push_str(a);
    }
    full
}

/// What adb printed, or the error its exit status is.
fn captured(
    serial: Option<&str>,
    subcommand: &str,
    args: &[&str],
    output: &std::process::Output,
) -> Result<(String, String), AdbError> {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        let stderr = if subcommand == "uninstall" && !stdout.trim().is_empty() {
            if stderr.trim().is_empty() {
                stdout
            } else {
                format!("{}\nstdout: {}", stderr.trim_end(), stdout.trim_end())
            }
        } else {
            stderr
        };
        return Err(or_starting(AdbError::NonZeroExit {
            subcommand: as_run(subcommand, args),
            serial: serial.map(str::to_owned),
            code: output.status.code().unwrap_or(-1),
            stderr,
        }));
    }
    Ok((stdout, stderr))
}

/// Run `cmd` with `input` on its standard input, closed after it.
async fn output_fed(cmd: &mut Command, input: &[u8]) -> io::Result<std::process::Output> {
    use tokio::io::AsyncWriteExt;
    let mut child = cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let pipe = child.stdin.take();
    let write = async move {
        match pipe {
            Some(mut pipe) => pipe.write_all(input).await,
            None => Err(io::Error::other("adb's standard input was not piped")),
        }
    };
    // an adb that fails before it reads closes the pipe, and its exit
    // status and stderr say why; the broken pipe does not
    let (written, output) = tokio::join!(write, child.wait_with_output());
    let output = output?;
    if output.status.success() {
        written?;
    }
    Ok(output)
}

impl AdbClient {
    /// Default constructor — uses the adb [`adb_path`] resolves.
    #[must_use]
    pub fn new() -> Self {
        AdbClient { binary: None }
    }

    /// Build with an explicit `adb` binary path (useful for tests or
    /// non-PATH SDK installs).
    #[must_use]
    pub fn with_binary(binary: impl Into<String>) -> Self {
        AdbClient {
            binary: Some(binary.into()),
        }
    }

    pub(crate) fn cmd(&self) -> Command {
        let mut c = match self.binary.as_deref() {
            Some(b) => Command::new(b),
            None => Command::new(&adb_path().0),
        };
        // A command abandoned at its time limit does not outlive it.
        c.kill_on_drop(true);
        // `adb shell` reads the input it is given to its end: a script's
        // `while read` loop around smix lost its other lines to it
        c.stdin(std::process::Stdio::null());
        c
    }

    /// Refuse before running anything when the default adb cannot start.
    pub(crate) fn usable(&self) -> Result<(), AdbError> {
        if self.binary.is_some() {
            return Ok(());
        }
        adb_usable().map_err(AdbError::CannotStart)
    }

    pub(crate) async fn run_output(
        &self,
        serial: Option<&str>,
        subcommand: &str,
        args: &[&str],
    ) -> Result<std::process::Output, AdbError> {
        self.run_fed(serial, subcommand, args, None).await
    }

    /// [`Self::run_output`] with `fed` as adb's standard input.
    async fn run_fed(
        &self,
        serial: Option<&str>,
        subcommand: &str,
        args: &[&str],
        fed: Option<&[u8]>,
    ) -> Result<std::process::Output, AdbError> {
        self.usable()?;
        let mut cmd = self.cmd();
        if let Some(s) = serial {
            cmd.args(["-s", s]);
        }
        // first token of subcommand for error wrapping
        for w in subcommand.split_whitespace() {
            cmd.arg(w);
        }
        for a in args {
            cmd.arg(a);
        }
        smix_lease::reach::may_run(cmd.as_std())?;
        let limit = command_limit(subcommand);
        let _span = smix_timing::span_with(|| format!("spawn adb {subcommand} {}", args.join(" ")));
        let output = async {
            match fed {
                Some(input) => output_fed(&mut cmd, input).await,
                None => cmd.output().await,
            }
        };
        tokio::time::timeout(limit, output)
            .await
            .map_err(|_| AdbError::TimedOut {
                subcommand: as_run(subcommand, args),
                serial: serial.map(str::to_owned),
                after: limit,
            })?
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    AdbError::BinaryNotFound
                } else {
                    e.into()
                }
            })
    }

    pub(crate) async fn run_capture(
        &self,
        serial: Option<&str>,
        subcommand: &str,
        args: &[&str],
    ) -> Result<(String, String), AdbError> {
        let output = self.run_output(serial, subcommand, args).await?;
        captured(serial, subcommand, args, &output)
    }

    /// `adb -s <serial> shell <script>` with `input` as the script's
    /// standard input: a value that must not stand in adb's argument list
    /// goes there, and the script reads it.
    pub(crate) async fn shell_fed(
        &self,
        serial: &str,
        script: &str,
        input: &[u8],
    ) -> Result<String, AdbError> {
        let (serial, args) = (Some(serial), [script]);
        let output = self.run_fed(serial, "shell", &args, Some(input)).await?;
        Ok(captured(serial, "shell", &args, &output)?.0)
    }

    /// `adb devices -l` — list all attached devices/emulators.
    pub async fn devices(&self) -> Result<Vec<AdbDevice>, AdbError> {
        let (stdout, _) = self.run_capture(None, "devices", &["-l"]).await?;
        parse_devices_stdout(&stdout)
    }

    /// `adb -s <serial> install -r <apk>` — install (or upgrade) an apk.
    pub async fn install(&self, serial: &str, apk_path: &Path) -> Result<(), AdbError> {
        let path = apk_path.to_string_lossy();
        self.run_capture(Some(serial), "install", &["-r", &path])
            .await?;
        Ok(())
    }

    /// Spawn `adb -s <serial> shell <cmd...>` and hand back the child rather
    /// than waiting for it.
    ///
    /// For device commands that run until stopped — `screenrecord` is the
    /// one. The caller owns the child, and how it ends matters: screenrecord
    /// only finalizes a playable mp4 when it gets SIGINT, so killing the
    /// child outright leaves a file with no moov atom.
    pub fn spawn_shell(
        &self,
        serial: &str,
        cmd: &[&str],
    ) -> Result<tokio::process::Child, AdbError> {
        let mut c = self.cmd();
        c.args(["-s", serial, "shell"]);
        for a in cmd {
            c.arg(a);
        }
        c.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        smix_lease::reach::may_run(c.as_std())?;
        c.spawn().map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                AdbError::BinaryNotFound
            } else {
                AdbError::Spawn(e)
            }
        })
    }

    /// `adb -s <serial> pull <remote> <local>` — copy a file off the device.
    pub async fn pull(&self, serial: &str, remote: &str, local: &Path) -> Result<(), AdbError> {
        let local = local.to_string_lossy();
        self.run_capture(Some(serial), "pull", &[remote, &local])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> push <local> <remote>` — copy a file onto the device.
    pub async fn push(&self, serial: &str, local: &Path, remote: &str) -> Result<(), AdbError> {
        let local = local.to_string_lossy();
        self.run_capture(Some(serial), "push", &[&local, remote])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> shell am broadcast -a <action> [-d <data>]`.
    ///
    /// Note that `result=0` is the ordinary answer — it means the broadcast
    /// was delivered and nothing set a result code, not that anything failed.
    pub async fn broadcast(
        &self,
        serial: &str,
        action: &str,
        data: Option<&str>,
    ) -> Result<(), AdbError> {
        let mut args: Vec<&str> = vec!["am", "broadcast", "-a", action];
        if let Some(d) = data {
            args.push("-d");
            args.push(d);
        }
        self.run_capture(Some(serial), "shell", &args).await?;
        Ok(())
    }

    /// `adb -s <serial> uninstall <pkg>` — uninstall a package.
    pub async fn uninstall(&self, serial: &str, package: &str) -> Result<(), AdbError> {
        self.run_capture(Some(serial), "uninstall", &[package])
            .await?;
        Ok(())
    }

    /// `adb -s <serial> shell am force-stop <pkg>` — force-stop a package.
    pub async fn force_stop(&self, serial: &str, package: &str) -> Result<(), AdbError> {
        self.run_capture(Some(serial), "shell", &["am", "force-stop", package])
            .await?;
        Ok(())
    }
}
