//! Which AVD an emulator runs, read within a time limit.
//!
//! An emulator whose console stops answering keeps `adb -s <serial> emu
//! avd name` waiting for as long as the console stays silent; every command
//! that first lists the emulators by name waited with it, for tens of
//! minutes. The read now ends at [`AVD_NAME_BOUND`] and says why there is
//! no name.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::bounded::{Unfinished, output_within};

/// How long an emulator's console is given to name its AVD.
///
/// No single `emu avd name` call has been timed. What the value rests on
/// is timings of work that contains the call: 310 timed spans of "list the
/// live devices and ask each its name", every one under 1 ms, at a 1-minute
/// load of 2 to 50, and medians of 21 to 67 ms for whole commands at a load
/// up to 263.
pub const AVD_NAME_BOUND: Duration = Duration::from_secs(5);

/// Why an emulator's AVD name could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameUnread {
    /// The console did not answer within the bound; adb was ended.
    #[error(
        "the console of {serial} did not answer `emu avd name` within {}s",
        after.as_secs()
    )]
    NoAnswer {
        /// The emulator's serial.
        serial: String,
        /// How long it was given.
        after: Duration,
    },
    /// adb could not be run.
    #[error("`adb -s {serial} emu avd name` could not be run: {error}")]
    NotRun {
        /// The emulator's serial.
        serial: String,
        /// The system's words for it.
        error: String,
    },
    /// adb ended and what it said is not one AVD name.
    #[error("`adb -s {serial} emu avd name` did not name one AVD: {said:?}")]
    NoName {
        /// The emulator's serial.
        serial: String,
        /// Its stdout and stderr, trimmed.
        said: String,
    },
}

/// The emulators whose `adb emu avd name` did not answer in this process,
/// and when: asked again within [`NOT_ASKED_AGAIN_FOR`], each would cost
/// the whole bound once more for the same answer. A command reads the
/// names more than once (the departure check, then the command's own look).
static UNANSWERED: Mutex<Unanswered> = Mutex::new(Unanswered(Vec::new()));

/// How long an adb call that did not answer is taken as still silent.
/// Short, because a process that lives longer than one command may see the
/// emulator recover, or another one take its port.
const NOT_ASKED_AGAIN_FOR: Duration = Duration::from_secs(60);

/// Serials whose adb call did not answer, each with when.
///
/// Keyed by serial alone, and a serial is a console port, so an emulator
/// that takes the port of one recorded here is covered by the record. The
/// console itself is asked before the record is looked at, so such an
/// emulator is read at once when its console answers; only one whose
/// console this process cannot read either is said unread without its own
/// adb call, for what is left of [`NOT_ASKED_AGAIN_FOR`].
struct Unanswered(Vec<(NameUnread, Instant)>);

impl Unanswered {
    /// The record for `serial` still in force at `now`; records past
    /// [`NOT_ASKED_AGAIN_FOR`] are dropped.
    fn known(&mut self, serial: &str, now: Instant) -> Option<NameUnread> {
        self.0
            .retain(|(_, at)| now.saturating_duration_since(*at) < NOT_ASKED_AGAIN_FOR);
        self.0
            .iter()
            .find(|(u, _)| matches!(u, NameUnread::NoAnswer { serial: s, .. } if s == serial))
            .map(|(u, _)| u.clone())
    }

    fn record(&mut self, unread: NameUnread, at: Instant) {
        self.0.push((unread, at));
    }
}

fn unanswered() -> std::sync::MutexGuard<'static, Unanswered> {
    UNANSWERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The AVD the emulator `serial` runs, from its console on `port`; through
/// `adb emu` when the console will not answer this process (a token it
/// cannot read, a console that is not where the serial says).
///
/// The console is given its own [`crate::server::TIMEOUT`] first, so a
/// console that accepts and then says nothing is given that and
/// [`AVD_NAME_BOUND`] together before the name is said unread.
pub(crate) fn avd_name_of(
    bin: &std::path::Path,
    serial: &str,
    port: &str,
) -> Result<String, NameUnread> {
    if let Some(name) = port
        .parse()
        .ok()
        .and_then(|p| crate::server::console_avd_name(p).ok())
    {
        return Ok(name);
    }
    if let Some(known) = unanswered().known(serial, Instant::now()) {
        return Err(known);
    }
    let mut cmd = std::process::Command::new(bin);
    cmd.args(["-s", serial, "emu", "avd", "name"]);
    let out = match output_within(&mut cmd, AVD_NAME_BOUND) {
        Ok(out) => out,
        Err(Unfinished::TimedOut { .. }) => {
            let unread = NameUnread::NoAnswer {
                serial: serial.to_string(),
                after: AVD_NAME_BOUND,
            };
            unanswered().record(unread.clone(), Instant::now());
            return Err(unread);
        }
        Err(Unfinished::NotRun(e)) => {
            return Err(NameUnread::NotRun {
                serial: serial.to_string(),
                error: e.to_string(),
            });
        }
    };
    let text = String::from_utf8_lossy(&out.stdout);
    match out.status.success().then(|| one_name(&text)).flatten() {
        Some(name) => Ok(name),
        None => Err(NameUnread::NoName {
            serial: serial.to_string(),
            said: format!("{}{}", text, String::from_utf8_lossy(&out.stderr))
                .trim()
                .to_string(),
        }),
    }
}

/// The one AVD name in `adb emu avd name`'s answer, followed by nothing
/// but its `OK`.
fn one_name(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let name = lines.next()?;
    if name == "OK"
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return None;
    }
    match (lines.next(), lines.next()) {
        (None | Some("OK"), None) => Some(name.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_one_name_and_its_ok() {
        assert_eq!(one_name("sim-a_1.x\nOK\n").as_deref(), Some("sim-a_1.x"));
        assert_eq!(one_name("sim-a\n").as_deref(), Some("sim-a"));
        assert_eq!(one_name("OK\n"), None);
        assert_eq!(one_name("a\nb\n"), None);
        assert_eq!(one_name("not a name\nOK\n"), None);
    }

    #[test]
    fn the_reason_names_the_serial_the_question_and_the_bound() {
        let unread = NameUnread::NoAnswer {
            serial: "emulator-6610".into(),
            after: AVD_NAME_BOUND,
        };
        assert_eq!(
            unread.to_string(),
            "the console of emulator-6610 did not answer `emu avd name` within 5s"
        );
    }

    fn no_answer(serial: &str) -> NameUnread {
        NameUnread::NoAnswer {
            serial: serial.into(),
            after: AVD_NAME_BOUND,
        }
    }

    // red when `known` keeps a record at its expiry (`<` made `<=`, or no retain)
    #[test]
    fn a_silent_serial_is_asked_again_once_its_minute_is_out() {
        let t0 = Instant::now();
        let mut known = Unanswered(Vec::new());
        known.record(no_answer("emulator-6612"), t0);
        assert_eq!(known.known("emulator-6612", t0 + NOT_ASKED_AGAIN_FOR), None);
    }

    // red when records expire at once (`NOT_ASKED_AGAIN_FOR` zero, or a
    // retain that keeps nothing)
    #[test]
    fn a_silent_serial_is_not_asked_again_within_its_minute() {
        let t0 = Instant::now();
        let mut known = Unanswered(Vec::new());
        known.record(no_answer("emulator-6612"), t0);
        let just_before = t0 + NOT_ASKED_AGAIN_FOR - Duration::from_millis(1);
        assert_eq!(
            known.known("emulator-6612", just_before),
            Some(no_answer("emulator-6612"))
        );
    }

    // red when the lookup ignores the serial
    #[test]
    fn a_record_is_never_taken_for_another_serial() {
        let t0 = Instant::now();
        let mut known = Unanswered(Vec::new());
        known.record(no_answer("emulator-6612"), t0);
        assert_eq!(known.known("emulator-6614", t0), None);
    }

    /// A console on a port of its own that answers `avd name` with `avd`.
    fn console_naming(avd: &'static str) -> u16 {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port binds");
        let port = listener.local_addr().expect("it is bound").port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("the test connects");
            stream
                .write_all(b"Android Console: type 'help'\r\nOK\r\n")
                .expect("the test reads");
            let mut line = String::new();
            BufReader::new(stream.try_clone().expect("the socket clones"))
                .read_line(&mut line)
                .expect("the test asks");
            stream
                .write_all(format!("{avd}\r\nOK\r\n").as_bytes())
                .expect("the test reads");
        });
        port
    }

    // red when the record is looked at before the console is asked
    #[test]
    fn a_console_that_answers_is_read_though_its_serial_went_unanswered() {
        let port = console_naming("sim-recovered");
        let serial = format!("emulator-{port}");
        unanswered().record(no_answer(&serial), Instant::now());
        let read = avd_name_of(
            // never run: the console answers first
            std::path::Path::new("adb-that-is-never-run"),
            &serial,
            &port.to_string(),
        );
        assert_eq!(read, Ok("sim-recovered".to_string()));
    }

    // red when the adb call has no bound: the stand-in sleeps a minute
    #[test]
    fn a_console_that_accepts_and_says_nothing_is_given_its_own_limit_and_the_bound() {
        let dir = tempfile::tempdir().expect("a temp dir is available in tests");
        let adb = dir.path().join("adb");
        std::fs::write(&adb, "#!/bin/sh\nexec sleep 60\n").expect("the temp dir is writable");
        let mut perm = std::fs::metadata(&adb).expect("just written").permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&adb, perm).expect("the temp dir is writable");
        // accepted by the backlog and never answered
        let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("a local port binds");
        let port = silent.local_addr().expect("it is bound").port();
        let serial = format!("emulator-{port}");
        let began = Instant::now();
        let read = avd_name_of(&adb, &serial, &port.to_string());
        let took = began.elapsed();
        assert_eq!(read, Err(no_answer(&serial)));
        let both = crate::server::TIMEOUT + AVD_NAME_BOUND;
        assert!(took >= both, "took {took:?}, less than {both:?}");
        assert!(
            took < both + Duration::from_secs(3),
            "took {took:?}, past {both:?}"
        );
    }
}
