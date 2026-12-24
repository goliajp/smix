use super::*;

/// `GET /screenshot` over raw loopback TCP. Returns the PNG bytes.
///
/// The only way to photograph a physical iPhone: Apple exposes no screen
/// capture for one through `simctl` or `devicectl`, but `XCUIScreen` runs
/// inside the runner and works on device and simulator alike.
///
/// Raw TCP rather than an HTTP crate, which is what every other call to
/// the runner in this file does — one request to loopback does not earn a
/// dependency.
///
/// # Errors
///
/// The three failures are told apart because their fixes are not alike:
/// no runner (bring one up), a runner that refused (the device or the
/// session), and a body that is not a picture (worth saying rather than
/// writing a file nobody can open).
pub fn screenshot(port: u16) -> Result<Vec<u8>, ScreenshotError> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2))
        .map_err(|_| ScreenshotError::NoRunner { port })?;
    s.set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|_| ScreenshotError::NoRunner { port })?;
    s.write_all(b"GET /screenshot HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .map_err(|_| ScreenshotError::NoRunner { port })?;
    let mut buf = Vec::with_capacity(1 << 20);
    s.read_to_end(&mut buf)
        .map_err(|e| ScreenshotError::Truncated(e.to_string()))?;
    let status = parse_http_status(&buf).ok_or(ScreenshotError::NoRunner { port })?;
    let body = http_body(&buf).unwrap_or_default();
    if status != 200 {
        return Err(ScreenshotError::Refused {
            status,
            detail: String::from_utf8_lossy(body).trim().to_string(),
        });
    }
    // A zero-byte 200 is the failure this whole path exists to not have:
    // written to disk it becomes a file every later step treats as a
    // picture of the screen.
    if body.is_empty() {
        return Err(ScreenshotError::Empty);
    }
    Ok(body.to_vec())
}

/// Why a screenshot could not be fetched from the runner.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScreenshotError {
    /// Nothing is answering on the port. The sentence starts with the words
    /// every other call to a runner says it in.
    #[error(
        "{never} http://127.0.0.1:{port}: no runner is answering on port {port}, and this \
         device has no other way to be \
         seen: it does not offer devicectl's screenshot capability (a connected iPhone does \
         under Xcode 27; nothing does under Xcode <= 26), and simctl does not reach a phone.\n\
         Bring the runner up first:\n  smix runner up --device <device> --app <id>",
        never = smix_runner_client::NEVER_ANSWERED
    )]
    NoRunner {
        /// The port that was dialed.
        port: u16,
    },
    /// The runner answered, and said no.
    #[error(
        "the runner refused to capture the screen ({status}): {detail}\n\
         It is up, so this is the device or the session rather than the connection."
    )]
    Refused {
        /// HTTP status it answered with.
        status: u16,
        /// Whatever it said about why.
        detail: String,
    },
    /// 200 with nothing in it.
    #[error(
        "the runner answered 200 with an empty body — a zero-byte file is not a \
         screenshot, so nothing was written"
    )]
    Empty,
    /// The connection died mid-body.
    #[error("the screenshot body did not arrive in full: {0}")]
    Truncated(String),
}

/// The bytes after the blank line that ends an HTTP response's headers.
pub(crate) fn http_body(buf: &[u8]) -> Option<&[u8]> {
    buf.windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|at| &buf[at + 4..])
}

/// Parse the numeric status from an HTTP response's status line
/// (`HTTP/1.1 200 OK`).
pub(crate) fn parse_http_status(buf: &[u8]) -> Option<u16> {
    let line_end = buf
        .windows(2)
        .position(|w| w == b"\r\n")
        .unwrap_or(buf.len());
    let line = std::str::from_utf8(&buf[..line_end]).ok()?;
    line.split_whitespace().nth(1)?.parse::<u16>().ok()
}

/// Poll `GET /health` until it answers 200, the deadline passes, or the
/// device behind the port may not be reached any more.
pub(crate) fn wait_health_back(port: u16, timeout: std::time::Duration) -> bool {
    let deadline = smix_adb::wait::Deadline::after(timeout);
    loop {
        let look = deadline.look();
        if smix_lease::reach::may_ask(port).is_err() {
            return false;
        }
        // health-not-a-decider: waits for the socket to come back after a
        // bounce. Its answer is one input to a judgement made elsewhere.
        if health_ok(port) {
            return true;
        }
        if deadline.passed_by(look) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
