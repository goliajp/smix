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

/// A system service the wait asks to answer before it hands a device on.
///
/// A kernel that says it has booted, and holds, may still be bringing up
/// the services the first commands on the device go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// `dumpsys power`.
    Power,
    /// `dumpsys window`.
    Window,
}

impl Service {
    /// Every service the wait asks, in the order it asks them.
    pub const ALL: [Service; 2] = [Service::Power, Service::Window];

    /// The name `dumpsys` takes.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Service::Power => "power",
            Service::Window => "window",
        }
    }

    /// The shell command that asks it: the head of its dump.
    #[must_use]
    pub fn read(self) -> String {
        format!("dumpsys {} | head -3", self.name())
    }

    /// Whether `out`, what [`Service::read`] printed, is the service's own
    /// dump, whose header names it. One not up yet prints `Can't find
    /// service: <name>`.
    #[must_use]
    pub fn answered_in(self, out: &str) -> bool {
        let out = out.to_ascii_lowercase();
        let name = self.name();
        out.contains(&format!("{name} manager")) || out.contains(&format!("dumpsys {name}"))
    }
}

/// What the wait hands on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The kernel that held the boot.
    pub boot_id: String,
    /// The services that had not answered under that kernel when the
    /// wait's time ran out, in [`Service::ALL`]'s order; empty once all did.
    pub unanswered: Vec<Service>,
}

/// Whether a run of readings has gone on long enough to trust.
#[derive(Debug, Default)]
pub struct Steadiness {
    run: Option<(Instant, String)>,
    // services that answered under the run; an answer from a kernel that
    // has since restarted says nothing of the one running now
    heard: Vec<Service>,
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
                    _ => {
                        self.run = Some((at, boot_id.clone()));
                        self.heard.clear();
                    }
                }
                self.run
                    .as_ref()
                    .is_some_and(|(since, _)| at.duration_since(*since) >= STEADY_FOR)
            }
            BootReading::Answer { booted: false, .. } | BootReading::NoAnswer => {
                self.run = None;
                self.heard.clear();
                false
            }
        }
    }

    /// `service` answered after the latest reading.
    pub fn heard(&mut self, service: Service) {
        if self.run.is_some() && !self.heard.contains(&service) {
            self.heard.push(service);
        }
    }

    /// The services that have not answered under the current run; none
    /// while there is no run, as a device not booted is not asked.
    #[must_use]
    pub fn unheard(&self) -> Vec<Service> {
        if self.run.is_none() {
            return Vec::new();
        }
        Service::ALL
            .into_iter()
            .filter(|s| !self.heard.contains(s))
            .collect()
    }

    /// Whether the wait hands the device on after the reading `observe`
    /// judged `held`: once every service has answered under the run, or,
    /// when its time has run out, with the ones that did not. `None` while
    /// it waits on.
    #[must_use]
    pub fn hand_on(&self, held: bool, out_of_time: bool) -> Option<Vec<Service>> {
        let unheard = self.unheard();
        (held && (unheard.is_empty() || out_of_time)).then_some(unheard)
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

    /// Whether `service` answers now with its own dump. A read that fails
    /// is a service not heard yet, which the wait asks again.
    pub async fn service_answers(&self, serial: &str, service: Service) -> bool {
        self.run_capture(Some(serial), "shell", &[&service.read()])
            .await
            .is_ok_and(|(out, _)| service.answered_in(&out))
    }

    /// The services that do not answer now, each asked once, in
    /// [`Service::ALL`]'s order.
    pub async fn unanswered_services(&self, serial: &str) -> Vec<Service> {
        let mut unanswered = Vec::new();
        for service in Service::ALL {
            if !self.service_answers(serial, service).await {
                unanswered.push(service);
            }
        }
        unanswered
    }

    /// Poll until Android has said it finished booting, from one kernel,
    /// for `STEADY_FOR` without a break, and every [`Service`] has answered
    /// under that kernel; the answer is that kernel's boot id. When the
    /// boot holds and a service has not answered by `within`, the device
    /// is handed on naming it.
    ///
    /// Not the first `sys.boot_completed=1`: after a snapshot restore the
    /// kernel may restart seconds later, and a command sent in between
    /// fails in ways that read like the app's fault. The services are
    /// asked during the same readings, so one that is up costs the wait no
    /// more than its read.
    pub async fn wait_for_boot(&self, serial: &str, within: Duration) -> Result<Held, AdbError> {
        let deadline = wait::Deadline::after(within);
        let mut steady = Steadiness::default();
        loop {
            let look = deadline.look();
            let reading = self
                .boot_reading(serial)
                .await
                .unwrap_or(BootReading::NoAnswer);
            let held = steady.observe(Instant::now(), &reading);
            for service in steady.unheard() {
                if self.service_answers(serial, service).await {
                    steady.heard(service);
                }
            }
            if let Some(unanswered) = steady.hand_on(held, deadline.passed_by(look))
                && let BootReading::Answer { boot_id, .. } = &reading
            {
                return Ok(Held {
                    boot_id: boot_id.clone(),
                    unanswered,
                });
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

    // replays readings one second apart, each service in `answering`
    // answering when asked at that second; the wait's time is out from
    // second `out_of_time_at`. The second it hands on, with what had not
    // answered
    fn hand_on_at(
        steps: &[(BootReading, &[Service])],
        out_of_time_at: usize,
    ) -> Option<(usize, Vec<Service>)> {
        let t0 = Instant::now();
        let mut s = Steadiness::default();
        steps.iter().enumerate().find_map(|(i, (r, answering))| {
            let held = s.observe(t0 + Duration::from_secs(i as u64), r);
            for service in s.unheard() {
                if answering.contains(&service) {
                    s.heard(service);
                }
            }
            s.hand_on(held, i >= out_of_time_at).map(|left| (i, left))
        })
    }

    const ALL: &[Service] = &Service::ALL;
    const NONE: &[Service] = &[];

    #[test]
    fn services_that_answer_from_the_first_booted_reading_do_not_delay_the_hand_on() {
        let steps: Vec<_> = (0..20).map(|_| (booted("a"), ALL)).collect();
        assert_eq!(hand_on_at(&steps, 180), Some((10, vec![])));
    }

    #[test]
    fn a_service_that_answers_after_the_steady_window_is_waited_for() {
        let steps: Vec<_> = (0..20)
            .map(|i| {
                let answering: &[Service] = if i >= 14 { ALL } else { &[Service::Window] };
                (booted("a"), answering)
            })
            .collect();
        assert_eq!(hand_on_at(&steps, 180), Some((14, vec![])));
    }

    #[test]
    fn an_answer_under_a_kernel_that_restarted_does_not_count() {
        let mut steps: Vec<_> = (0..3).map(|_| (booted("a"), ALL)).collect();
        steps.extend((0..17).map(|_| (booted("b"), &[Service::Window][..])));
        assert_eq!(hand_on_at(&steps, 19), Some((19, vec![Service::Power])));
    }

    #[test]
    fn a_boot_held_when_the_time_runs_out_is_handed_on_naming_what_did_not_answer() {
        let steps: Vec<_> = (0..20).map(|_| (booted("a"), NONE)).collect();
        assert_eq!(
            hand_on_at(&steps, 15),
            Some((15, vec![Service::Power, Service::Window]))
        );
        let window_only: Vec<_> = (0..20)
            .map(|_| (booted("a"), &[Service::Power][..]))
            .collect();
        assert_eq!(
            hand_on_at(&window_only, 15),
            Some((15, vec![Service::Window]))
        );
    }

    #[test]
    fn a_boot_not_held_when_the_time_runs_out_is_not_handed_on() {
        let steps: Vec<_> = (0..20).map(|_| (BootReading::NoAnswer, ALL)).collect();
        assert_eq!(hand_on_at(&steps, 5), None);
    }

    #[test]
    fn a_service_answered_when_its_own_dump_heads_the_output() {
        let power = "POWER MANAGER (dumpsys power)\n\nPower Manager State:\n";
        let window = "WINDOW MANAGER LAST ANR (dumpsys window lastanr)\n  <no ANR has occurred since boot>\n";
        let missing = |name: &str| format!("Can't find service: {name}\n");
        assert!(Service::Power.answered_in(power));
        assert!(Service::Window.answered_in(window));
        assert!(!Service::Power.answered_in(window));
        assert!(!Service::Window.answered_in(power));
        assert!(!Service::Power.answered_in(&missing("power")));
        assert!(!Service::Window.answered_in(&missing("window")));
        assert!(!Service::Power.answered_in(""));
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
