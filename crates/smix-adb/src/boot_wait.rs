//! Waiting for an emulator smix started to finish booting.

use std::time::{Duration, Instant};

use crate::{AdbClient, AdbError, wait};

/// How long the device has to keep answering "booted", from the same
/// kernel, before it is handed on.
///
/// An emulator restoring its snapshot either carries on from it, or its
/// kernel restarts a few seconds after the restore: adb drops the device,
/// lists it again, and `sys.boot_completed` reads 1 both before and after.
/// Which of the two happens could not be told in advance (not from how
/// the snapshot was saved, the console port, load, or load time). The
/// restart was seen to begin at most about three seconds after the first
/// `1`, or before adb listed the device at all; ten seconds is three times
/// that.
pub const STEADY_FOR: Duration = Duration::from_secs(10);

/// One poll of the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootReading {
    /// The shell command did not complete: the device is offline, absent,
    /// or the transport broke mid-command.
    NoAnswer,
    /// Android answered, with whether it has finished booting and the
    /// kernel's boot id.
    Answer { booted: bool, boot_id: String },
}

/// Whether a run of readings has gone on long enough to trust.
#[derive(Debug, Default)]
pub struct Steadiness {
    run: Option<(Instant, String)>,
}

impl Steadiness {
    /// Take one reading made at `at`; true once the device has said
    /// "booted" from one boot id, with no failed or unbooted reading in
    /// between, for at least `STEADY_FOR`.
    pub fn observe(&mut self, at: Instant, reading: &BootReading) -> bool {
        match reading {
            BootReading::Answer {
                booted: true,
                boot_id,
            } => {
                match &self.run {
                    Some((_, id)) if id == boot_id => {}
                    _ => self.run = Some((at, boot_id.clone())),
                }
                self.run
                    .as_ref()
                    .is_some_and(|(since, _)| at.duration_since(*since) >= STEADY_FOR)
            }
            BootReading::Answer { booted: false, .. } | BootReading::NoAnswer => {
                self.run = None;
                false
            }
        }
    }
}

/// `getprop sys.boot_completed; cat …/boot_id` output → a reading.
pub fn parse_reading(out: &str) -> BootReading {
    let mut lines = out.lines().map(str::trim);
    let booted = lines.next() == Some("1");
    match lines.next() {
        Some(id) if !id.is_empty() => BootReading::Answer {
            booted,
            boot_id: id.to_string(),
        },
        _ => BootReading::NoAnswer,
    }
}

/// What a device read after its boot has to say for the boot to stand:
/// booted, from the kernel `seen` when it was handed on.
///
/// # Errors
///
/// What was read instead, in words.
pub fn same_boot(seen: &str, reading: &BootReading) -> Result<(), String> {
    match reading {
        BootReading::Answer {
            booted: true,
            boot_id,
        } if boot_id == seen => Ok(()),
        BootReading::Answer {
            booted: true,
            boot_id,
        } => Err(format!(
            "its kernel restarted: boot id {seen} when it was handed on, {boot_id} now"
        )),
        BootReading::Answer { booted: false, .. } => {
            Err("it no longer says it has finished booting".to_string())
        }
        BootReading::NoAnswer => Err("it gave no boot id".to_string()),
    }
}

impl AdbClient {
    /// One reading of whether Android has booted and from which kernel.
    ///
    /// # Errors
    ///
    /// When the shell command did not complete: the device is offline,
    /// absent, or the transport broke mid-command.
    pub async fn boot_reading(&self, serial: &str) -> Result<BootReading, AdbError> {
        let (out, _) = self
            .run_capture(
                Some(serial),
                "shell",
                &["getprop sys.boot_completed; cat /proc/sys/kernel/random/boot_id"],
            )
            .await?;
        Ok(parse_reading(&out))
    }

    /// Poll until Android has said it finished booting, from one kernel,
    /// for `STEADY_FOR` without a break; the answer is that kernel's boot
    /// id.
    ///
    /// Not the first `sys.boot_completed=1`: after a snapshot restore the
    /// kernel may restart seconds later, and a command sent in between
    /// fails in ways that read like the app's fault.
    pub async fn wait_for_boot(&self, serial: &str, within: Duration) -> Result<String, AdbError> {
        let deadline = wait::Deadline::after(within);
        let mut steady = Steadiness::default();
        loop {
            let look = deadline.look();
            let reading = self
                .boot_reading(serial)
                .await
                .unwrap_or(BootReading::NoAnswer);
            if steady.observe(Instant::now(), &reading)
                && let BootReading::Answer { boot_id, .. } = &reading
            {
                return Ok(boot_id.clone());
            }
            if deadline.passed_by(look) {
                return Err(AdbError::Malformed {
                    subcommand: "getprop sys.boot_completed".to_string(),
                    detail: format!(
                        "{serial} did not report a completed boot that held for {}s \
                         (last reading: {reading:?})",
                        STEADY_FOR.as_secs()
                    ),
                });
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn booted(id: &str) -> BootReading {
        BootReading::Answer {
            booted: true,
            boot_id: id.to_string(),
        }
    }

    // replays readings one second apart; the second at which it is handed on
    fn handed_on_at(readings: &[BootReading]) -> Option<usize> {
        let t0 = Instant::now();
        let mut s = Steadiness::default();
        readings
            .iter()
            .enumerate()
            .find(|(i, r)| s.observe(t0 + Duration::from_secs(*i as u64), r))
            .map(|(i, _)| i)
    }

    #[test]
    fn a_device_that_carries_on_from_its_snapshot_is_handed_on_after_ten_steady_seconds() {
        let r: Vec<_> = (0..20).map(|_| booted("a")).collect();
        assert_eq!(handed_on_at(&r), Some(10));
    }

    #[test]
    fn a_kernel_restart_after_the_restore_starts_the_count_again() {
        // the shape seen on mini2: booted for a second, dropped, back
        // unbooted under a new boot id, then booted for good
        let mut r = vec![BootReading::NoAnswer, booted("a"), BootReading::NoAnswer];
        r.extend((0..3).map(|_| BootReading::Answer {
            booted: false,
            boot_id: "b".into(),
        }));
        r.extend((0..15).map(|_| booted("b")));
        assert_eq!(handed_on_at(&r), Some(6 + 10));
    }

    #[test]
    fn a_new_boot_id_alone_starts_the_count_again() {
        let mut r: Vec<_> = (0..5).map(|_| booted("a")).collect();
        r.extend((0..15).map(|_| booted("b")));
        assert_eq!(handed_on_at(&r), Some(5 + 10));
    }

    #[test]
    fn one_failed_reading_breaks_the_run() {
        let mut r: Vec<_> = (0..9).map(|_| booted("a")).collect();
        r.push(BootReading::NoAnswer);
        r.extend((0..15).map(|_| booted("a")));
        assert_eq!(handed_on_at(&r), Some(10 + 10));
    }

    #[test]
    fn a_device_that_never_holds_is_never_handed_on() {
        let r: Vec<_> = (0..30)
            .map(|i| {
                if i % 5 == 4 {
                    BootReading::NoAnswer
                } else {
                    booted("a")
                }
            })
            .collect();
        assert_eq!(handed_on_at(&r), None);
    }

    #[test]
    fn the_reading_is_parsed_from_the_two_lines() {
        assert_eq!(parse_reading("1\nf780a39f-1\n"), booted("f780a39f-1"));
        assert_eq!(
            parse_reading("\r\nf780a39f-1\r\n"),
            BootReading::Answer {
                booted: false,
                boot_id: "f780a39f-1".into()
            }
        );
        assert_eq!(parse_reading("1\n"), BootReading::NoAnswer);
        assert_eq!(parse_reading(""), BootReading::NoAnswer);
    }

    #[test]
    fn a_boot_stands_only_while_the_same_kernel_says_booted() {
        assert_eq!(same_boot("a", &booted("a")), Ok(()));
        let restarted = same_boot("a", &booted("b")).unwrap_err();
        assert!(
            restarted.contains("boot id a") && restarted.contains("b now"),
            "{restarted}"
        );
        let unbooted = BootReading::Answer {
            booted: false,
            boot_id: "a".into(),
        };
        assert!(same_boot("a", &unbooted).unwrap_err().contains("no longer"));
        assert!(
            same_boot("a", &BootReading::NoAnswer)
                .unwrap_err()
                .contains("no boot id")
        );
    }
}
