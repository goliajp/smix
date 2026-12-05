//! Starting simctl video recordings for the CLI and rolling H.264 captures.

use std::{io, path::Path, process::Stdio};
use tokio::process::{Child, Command};

pub(crate) fn command(udid: &str) -> Command {
    let mut cmd = Command::new("xcrun");
    cmd.args(["simctl", "io", udid, "recordVideo"])
        .stdin(Stdio::null());
    cmd
}

/// An H.264 segment owned by the process producing a rolling capture.
/// Dropping it kills the recorder. Call finish to let simctl flush the movie.
pub struct VideoSegment(Child);

impl VideoSegment {
    /// Start a fresh segment, overwriting any previous file at the requested path.
    pub fn start(udid: &str, path: &Path) -> io::Result<Self> {
        command(udid)
            .args(["--codec=h264", "--force"])
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map(Self)
    }

    /// Ask simctl to finish and reap it. The caller checks the actual movie
    /// for a decodable stream, including when simctl has already exited.
    pub async fn finish(mut self) -> io::Result<std::process::ExitStatus> {
        if let Some(pid) = self.0.id() {
            // SAFETY: the child has not been reaped; SIGINT finalizes the movie.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGINT) };
        }
        self.0.wait().await
    }
}
