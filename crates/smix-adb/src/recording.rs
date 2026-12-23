//! Record into a fresh device file and publish the finished capture on the host.
use crate::{AdbClient, AdbError};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Child;

const PREFIX: &str = "/data/local/tmp/smix-record-";

/// The device shell waits for a line on stdin before interrupting its own
/// recorder. Its exit status is the recorder's, including an encoder failure.
pub struct Recording {
    client: AdbClient,
    child: Child,
    serial: String,
    remote: String,
    destination: PathBuf,
}

impl AdbClient {
    /// Start a recording whose device path belongs only to this invocation.
    pub async fn start_recording(
        &self,
        serial: &str,
        destination: &Path,
    ) -> Result<Recording, AdbError> {
        let reply = self
            .shell(serial, &["mktemp", &format!("{PREFIX}XXXXXX")])
            .await?;
        let remote = reply.trim();
        if !remote.strip_prefix(PREFIX).is_some_and(|suffix| {
            suffix.len() == 6 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
        }) {
            return Err(AdbError::Malformed {
                subcommand: "shell mktemp".into(),
                detail: reply,
            });
        }
        let script = format!(
            "screenrecord {remote} </dev/null & recorder=$!; read -r stop; kill -INT \"$recorder\" 2>/dev/null; wait \"$recorder\""
        );
        smix_lease::reach::may_send(serial)?;
        let spawned = self
            .cmd()
            .args(["-s", serial, "shell", "-T", &script])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();
        match spawned {
            Ok(child) => Ok(Recording {
                client: self.clone(),
                child,
                serial: serial.into(),
                remote: remote.into(),
                destination: destination.into(),
            }),
            Err(e) => {
                self.remove_recording(serial, remote).await;
                Err(e.into())
            }
        }
    }

    async fn remove_recording(&self, serial: &str, remote: &str) {
        if let Err(e) = self.shell(serial, &["rm", "-f", remote]).await {
            eprintln!("could not remove recording {remote} on {serial}: {e}");
        }
    }
}

impl Recording {
    /// Wait for the encoder to finalize the MP4 before replacing the host file.
    pub async fn finish(self) -> Result<(), AdbError> {
        let Self {
            client,
            mut child,
            serial,
            remote,
            destination,
        } = self;
        // the word that stops the recorder goes to the device as well
        if let Err(why) = smix_lease::reach::may_send(&serial) {
            eprintln!("left on {serial}: the unfinished recording {remote}");
            return Err(why.into());
        }
        let result = async {
            if let Some(mut stdin) = child.stdin.take() {
                match stdin.write_all(b"stop\n").await {
                    Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => return Err(e.into()),
                    _ => {}
                }
            }
            let after = crate::command_limit("shell");
            let out = tokio::time::timeout(after, child.wait_with_output())
                .await
                .map_err(|_| AdbError::TimedOut {
                    subcommand: "shell screenrecord".into(),
                    serial: Some(serial.clone()),
                    after,
                })??;
            if !out.status.success() {
                return Err(AdbError::NonZeroExit {
                    subcommand: "shell screenrecord".into(),
                    serial: Some(serial.clone()),
                    code: out.status.code().unwrap_or(-1),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                });
            }
            let parent = destination
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let staged = tempfile::NamedTempFile::new_in(parent)?;
            client.pull(&serial, &remote, staged.path()).await?;
            if staged.path().metadata()?.len() == 0 {
                return Err(AdbError::Malformed {
                    subcommand: "pull recording".into(),
                    detail: format!("empty recording from {serial}"),
                });
            }
            staged.persist(destination).map_err(|e| e.error)?;
            Ok(())
        }
        .await;
        client.remove_recording(&serial, &remote).await;
        result
    }
}
