//! Questions asked of the adb server and of an emulator's console over
//! their own sockets, instead of by starting the adb client.
//!
//! Each start of the client costs ~10 ms, and a device command asked two
//! or three questions that way before doing anything: which devices are
//! there, which AVD each emulator is, which device a forwarded port
//! reaches. The client answers each by sending one line to one of these
//! two sockets; so does this.
//!
//! No adb server listening is an ordinary state — the client starts one
//! when it is first run — so a refused connection is the caller's cue to
//! run the client, not a failure.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// How long connecting, and each read or write, may take on either socket.
/// Both are on this machine; a question answers in milliseconds.
pub const TIMEOUT: Duration = Duration::from_secs(2);

fn connect(port: u16) -> std::io::Result<TcpStream> {
    let stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(stream)
}

/// The adb server's port: `ANDROID_ADB_SERVER_PORT`, as the client reads
/// it, or 5037.
fn server_port() -> u16 {
    std::env::var("ANDROID_ADB_SERVER_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(5037)
}

/// A request to the adb server: the service's length in four hex digits,
/// then the service.
fn request(service: &str) -> String {
    format!("{:04x}{service}", service.len())
}

/// The payload of a `host:` service's answer: `OKAY` or `FAIL`, four hex
/// digits of length, then that many bytes.
fn answer(mut from: impl Read) -> std::io::Result<String> {
    let mut status = [0u8; 4];
    from.read_exact(&mut status)?;
    let mut len = [0u8; 4];
    from.read_exact(&mut len)?;
    let len = std::str::from_utf8(&len)
        .ok()
        .and_then(|l| usize::from_str_radix(l, 16).ok())
        .ok_or_else(|| std::io::Error::other(format!("adb server sent length {len:?}")))?;
    let mut body = vec![0u8; len];
    from.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body).into_owned();
    match &status {
        b"OKAY" => Ok(body),
        _ => Err(std::io::Error::other(format!(
            "adb server answered {}: {body}",
            String::from_utf8_lossy(&status)
        ))),
    }
}

/// What the adb server answers to `service` (`host:devices`,
/// `host:list-forward`): the text the client would print for it.
///
/// # Errors
///
/// No server listening (`ConnectionRefused`), or what it answered.
pub fn host_query(service: &str) -> std::io::Result<String> {
    let mut stream = connect(server_port())?;
    stream.write_all(request(service).as_bytes())?;
    answer(stream)
}

/// The AVD the emulator whose console is on `port` is running, asked of
/// the console itself — what `adb emu avd name` does.
///
/// # Errors
///
/// The console did not answer, refused the token in
/// `~/.emulator_console_auth_token`, or named nothing.
pub fn console_avd_name(port: u16) -> std::io::Result<String> {
    let name = crate::parse_avd_name(&console(port, &["avd name"])?.remove(0));
    if name.is_empty() {
        return Err(std::io::Error::other("the console named no AVD"));
    }
    Ok(name)
}

/// Each of `commands` sent to the console of the emulator on `port`, in
/// order, and what each answered before its `OK`.
///
/// # Errors
///
/// The console did not answer, refused the token in
/// `~/.emulator_console_auth_token`, or refused a command (`KO`).
pub fn console(port: u16, commands: &[&str]) -> std::io::Result<Vec<String>> {
    let stream = connect(port)?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let banner = until_ok(&mut reader)?;
    if needs_auth(&banner) {
        let token = std::fs::read_to_string(auth_token_path()?)?;
        writer.write_all(format!("auth {}\r\n", token.trim()).as_bytes())?;
        until_ok(&mut reader)?;
    }
    let mut answers = Vec::with_capacity(commands.len());
    for c in commands {
        writer.write_all(format!("{c}\r\n").as_bytes())?;
        answers.push(until_ok(&mut reader)?);
    }
    let _ = writer.write_all(b"quit\r\n");
    Ok(answers)
}

fn auth_token_path() -> std::io::Result<std::path::PathBuf> {
    std::env::var_os("HOME")
        .map(|h| std::path::Path::new(&h).join(".emulator_console_auth_token"))
        .ok_or_else(|| std::io::Error::other("no HOME to find the console's token in"))
}

/// Whether a console's greeting asks for the token first.
fn needs_auth(banner: &str) -> bool {
    banner.contains("Authentication required")
}

/// The lines a console sends up to its `OK`; a `KO` line is its refusal.
fn until_ok(reader: &mut impl BufRead) -> std::io::Result<String> {
    let mut text = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Err(std::io::Error::other(format!(
                "the console closed before OK, after: {text:?}"
            )));
        }
        let trimmed = line.trim_end();
        if trimmed == "OK" {
            return Ok(text);
        }
        if let Some(why) = trimmed.strip_prefix("KO") {
            return Err(std::io::Error::other(format!("the console refused:{why}")));
        }
        text.push_str(trimmed);
        text.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_its_length_in_four_hex_digits() {
        assert_eq!(request("host:devices"), "000chost:devices");
        assert_eq!(request("host:list-forward"), "0011host:list-forward");
    }

    #[test]
    fn an_answer_is_its_payload_and_a_fail_is_an_error() {
        let ok = answer(&b"OKAY0015emulator-6554\tdevice\n"[..]).unwrap();
        assert_eq!(ok, "emulator-6554\tdevice\n");
        assert_eq!(answer(&b"OKAY0000"[..]).unwrap(), "");
        let fail = answer(&b"FAIL0007no such"[..]).unwrap_err();
        assert!(fail.to_string().contains("no such"), "{fail}");
        assert!(
            answer(&b"OKAY00zz"[..]).is_err(),
            "a length that is not hex"
        );
        assert!(
            answer(&b"OKAY0010short"[..]).is_err(),
            "a payload cut short"
        );
    }

    #[test]
    fn a_console_says_its_lines_up_to_ok_and_refuses_with_ko() {
        let greeting = "Android Console: Authentication required\r\n\
                        Android Console: type 'auth <auth_token>' to authenticate\r\n\
                        OK\r\nsim-smix-android-01\r\nOK\r\n";
        let mut r = BufReader::new(greeting.as_bytes());
        assert!(needs_auth(&until_ok(&mut r).unwrap()));
        assert_eq!(
            crate::parse_avd_name(&until_ok(&mut r).unwrap()),
            "sim-smix-android-01"
        );
        let mut r = BufReader::new("KO: bad auth token\r\n".as_bytes());
        assert!(
            until_ok(&mut r)
                .unwrap_err()
                .to_string()
                .contains("bad auth token")
        );
        let mut r = BufReader::new("half a line".as_bytes());
        assert!(until_ok(&mut r).is_err(), "closed before OK");
    }
}
