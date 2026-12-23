//! Whether an emulator is off, asked of its process, and ending one that
//! adb does not list.
//!
//! adb can stop listing an emulator that still runs: for some seconds after
//! a boot, while it saves its snapshot on the way out, or for good when it
//! hangs. An emulator is off when its process is gone. One that adb does not
//! list and that stays is ended by its pid, and only when this machine's
//! ledger says smix started exactly that process.

use smix_adb::EmulatorProcess;
use smix_lease::environment::{EnvChange, were};
use smix_lease::holder::end::end;
use smix_lease::holder::{self, Refusal};
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, ProcIdentity, Resource};
use std::time::{Duration, Instant};

/// How long an emulator adb does not list is given to quit or to return.
pub const RETURN_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_secs(1);

/// What became of an emulator adb did not list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Its process is not there: it is off.
    Gone,
    /// adb lists it again.
    Listed,
    /// Its process still runs and adb does not list it.
    Runs(EmulatorProcess),
}

/// Give the emulator on `serial` up to `within` to quit or to return to
/// adb, as `listed` tells it; `waits` is called once, before the first wait.
///
/// # Errors
///
/// The last look at the process table or at adb's list was not read.
pub fn settle(
    serial: &str,
    within: Duration,
    mut listed: impl FnMut() -> Result<bool, String>,
    waits: impl FnOnce(&EmulatorProcess),
) -> Result<Settled, String> {
    let until = Instant::now() + within;
    let mut waits = Some(waits);
    loop {
        let last = look(smix_adb::process_on(serial), &mut listed);
        match &last {
            Ok(Settled::Gone | Settled::Listed) => return last,
            Ok(Settled::Runs(process)) => {
                if let Some(waits) = waits.take() {
                    waits(process);
                }
            }
            Err(_) => {}
        }
        if Instant::now() >= until {
            return last;
        }
        std::thread::sleep(POLL);
    }
}

fn look(
    process: Result<Option<EmulatorProcess>, String>,
    listed: &mut impl FnMut() -> Result<bool, String>,
) -> Result<Settled, String> {
    if listed()? {
        return Ok(Settled::Listed);
    }
    Ok(process?.map_or(Settled::Gone, Settled::Runs))
}

/// The process the ledger says smix started as this AVD's emulator.
#[must_use]
pub fn started_by_smix<'a>(lease: &'a Lease, avd: &str) -> Option<&'a ProcIdentity> {
    let booted = lease
        .known_resources()
        .any(|r| matches!(r, Resource::Booted { by_us: true }));
    let started = lease.known_resources().find_map(|r| {
        if let Resource::Emulator {
            avd: of,
            proc: Some(started),
            ..
        } = r
            && of == avd
        {
            Some(started)
        } else {
            None
        }
    });
    started.filter(|_| booted)
}

/// Whether the live process `pid`, whose command line names the AVD, is
/// the one recorded: the same pid, and the start time the ledger kept.
fn is_the_recorded(pid: u32, recorded: &ProcIdentity, live: smix_lease::HolderProbe) -> bool {
    recorded.pid == pid && live.pid_exists && live.identity_matches
}

/// Whether nobody else's live session holds the emulator on `serial`: the
/// check every action that ends somebody's run goes through.
///
/// # Errors
///
/// Who holds it, or that this could not be read, in a sentence.
pub fn holder_allows(serial: &str, leases: &LeaseDir, action: &str) -> Result<(), String> {
    allowed_by(serial, holder::foreign_holder(leases, serial), action)
}

fn allowed_by(
    serial: &str,
    read: Result<Option<ProcIdentity>, holder::HolderUnreadable>,
    action: &str,
) -> Result<(), String> {
    match holder::may_end(read, false) {
        Ok(()) => Ok(()),
        Err(Refusal::Foreign(by)) => Err(format!(
            "{serial} is held by pid {} (`{}`), which is still alive, so nothing was ended. \
             `smix lease status --device {serial}` says what it has open.",
            by.pid, by.cmd
        )),
        Err(Refusal::Unreadable(u)) => Err(u.refusal(action)),
    }
}

/// End the emulator `process` that runs on `serial` without adb, when the
/// ledgers in `leases` say it is the one smix started; says the signal it
/// went on and the process.
///
/// # Errors
///
/// It was left running, and why, in a sentence that names it.
pub fn end_recorded(
    serial: &str,
    process: &EmulatorProcess,
    leases: &LeaseDir,
    action: &str,
) -> Result<(&'static str, ProcIdentity), String> {
    to_end(serial, &process.avd, process.pid, leases, action)
        .and_then(|recorded| Ok((end(&recorded)?, recorded)))
        .map_err(|why| left_running(serial, process, &why))
}

/// The process `action` may end for the emulator `avd` on `serial`, whose
/// live process is `pid`: the one the ledgers in `leases` say smix started,
/// and that no other live process holds.
///
/// # Errors
///
/// Why nothing may be ended, in a sentence.
pub fn to_end(
    serial: &str,
    avd: &str,
    pid: u32,
    leases: &LeaseDir,
    action: &str,
) -> Result<ProcIdentity, String> {
    let lease = smix_lease::store::read(leases, serial).map_err(|e| {
        format!("The ledger of {serial} could not be read ({e}), so nothing was ended.")
    })?;
    let Some(recorded) = lease.as_ref().and_then(|l| started_by_smix(l, avd)) else {
        return Err(
            "This machine's ledger has no record that smix started this process, so nothing \
             was ended: whoever started it stops it."
                .to_string(),
        );
    };
    // ending the process ends whatever runs on the device
    holder_allows(serial, leases, action)?;
    let live = holder::probe_checked(recorded)
        .map_err(|e| format!("The process table could not be read ({e}), so nothing was ended."))?;
    if !is_the_recorded(pid, recorded, live) {
        return Err(format!(
            "pid {pid} is not the process smix recorded starting for `{avd}` (pid {}, started \
             {}), so nothing was ended.",
            recorded.pid, recorded.started_at
        ));
    }
    Ok(recorded.clone())
}

/// Whether the emulator adb lists on `serial` can be the one smix started:
/// the process the ledgers in `leases` recorded still runs, or, where the
/// record names only the AVD, the one that runs on the port has that AVD. A
/// serial is a port, and somebody else's emulator can take it once smix's has
/// quit. A record that names no emulator says nothing against it.
///
/// # Errors
///
/// Another emulator is there; or the ledger or the process table could not be
/// read. Both in a sentence.
pub fn may_be_the_recorded(serial: &str, leases: &LeaseDir) -> Result<(), NotOurs> {
    may_be_recorded(serial, leases, smix_adb::process_on)
}

fn may_be_recorded(
    serial: &str,
    leases: &LeaseDir,
    process_on: impl Fn(&str) -> Result<Option<EmulatorProcess>, String>,
) -> Result<(), NotOurs> {
    let lease = smix_lease::store::read(leases, serial)
        .map_err(|e| NotOurs::Unread(format!("the ledger of {serial} could not be read ({e})")))?;
    let row = lease.as_ref().and_then(|lease| {
        lease.known_resources().find_map(|row| match row {
            Resource::Emulator { avd, proc, .. } => Some((avd, proc.as_ref())),
            _ => None,
        })
    });
    let Some((avd, recorded)) = row else {
        return Ok(());
    };
    let Some(recorded) = recorded else {
        return match process_on(serial) {
            Ok(Some(now)) if now.avd != *avd => Err(NotOurs::Another(format!(
                "smix recorded the AVD `{avd}` on {serial}, and the emulator there now is `{}` \
                 (pid {}), which was left alone",
                now.avd, now.pid
            ))),
            Ok(_) => Ok(()),
            Err(why) => Err(NotOurs::Unread(why)),
        };
    };
    match holder::probe_checked(recorded) {
        Ok(live) if is_the_recorded(recorded.pid, recorded, live) => Ok(()),
        Ok(_) => Err(NotOurs::Another(format!(
            "the emulator smix started on {serial} (pid {}, started {}) has quit, and the one \
             adb lists there is another, which was left alone",
            recorded.pid, recorded.started_at
        ))),
        Err(e) => Err(NotOurs::Unread(format!(
            "the process table could not be read ({e})"
        ))),
    }
}

/// The AVD the ledger in `leases` records for `serial` and the other one that
/// runs on its port now; `None` when no other is seen there. An AVD that was
/// started again is the same one: what a run changed is on its disk.
///
/// # Errors
///
/// The ledger or the process table could not be read; the sentence.
pub fn another_avd(serial: &str, leases: &LeaseDir) -> Result<Option<(String, String)>, String> {
    let lease = smix_lease::store::read(leases, serial)
        .map_err(|e| format!("the ledger of {serial} could not be read ({e})"))?;
    let recorded = lease.as_ref().and_then(|lease| {
        lease.known_resources().find_map(|row| match row {
            Resource::Emulator { avd, .. } => Some(avd.clone()),
            _ => None,
        })
    });
    let Some(recorded) = recorded else {
        return Ok(None);
    };
    let there = smix_adb::process_on(serial)?.map(|process| process.avd);
    Ok(there
        .filter(|there| *there != recorded)
        .map(|there| (recorded, there)))
}

/// What is said of settings that were changed on the AVD `quit` and are not
/// put on `there`, which has its port now.
#[must_use]
pub fn not_put_on(quit: &str, there: &str, changes: &[EnvChange]) -> String {
    format!(
        "the settings a run changed were on the emulator of AVD `{quit}`, which has quit; the one \
         of `{there}` has its port now and is left as it is. Before that run: {}",
        were(changes)
    )
}

/// Why the emulator on a serial is not taken for the one smix started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOurs {
    /// The one smix started has quit; the sentence.
    Another(String),
    /// It could not be told; the sentence.
    Unread(String),
}

impl std::fmt::Display for NotOurs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotOurs::Another(why) => f.write_str(why),
            NotOurs::Unread(why) => write!(f, "{why}, so nothing was stopped"),
        }
    }
}

/// What is said of an emulator that runs on `serial` once the wait is over
/// and that was not ended.
#[must_use]
pub fn left_running(serial: &str, process: &EmulatorProcess, why: &str) -> String {
    format!(
        "{serial}: its emulator process is still running (pid {}, AVD `{}`) and adb lists no \
         device for it {}s after smix began waiting. {why}",
        process.pid,
        process.avd,
        RETURN_WAIT.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs() -> Result<Option<EmulatorProcess>, String> {
        Ok(Some(EmulatorProcess {
            pid: 7,
            avd: "phone".into(),
            port: Some("6556".into()),
        }))
    }

    #[test]
    fn off_is_said_only_when_adb_and_the_process_table_both_answered() {
        let seen = |process, listed: Result<bool, &str>| {
            look(process, &mut || listed.map_err(str::to_owned))
        };
        assert_eq!(seen(Ok(None), Ok(false)), Ok(Settled::Gone));
        assert_eq!(seen(runs(), Ok(true)), Ok(Settled::Listed));
        assert!(matches!(seen(runs(), Ok(false)), Ok(Settled::Runs(p)) if p.pid == 7));
        assert_eq!(seen(Ok(None), Err("no list")), Err("no list".into()));
        assert_eq!(
            seen(Err("no table".into()), Ok(false)),
            Err("no table".into())
        );
    }

    fn somebody(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: "Thu Jan  1 00:00:00 2026".into(),
            cmd: "smix run flow.yaml".into(),
        }
    }

    #[test]
    fn a_holder_that_is_alive_or_was_not_read_stops_the_ending() {
        assert_eq!(
            allowed_by("emulator-6556", Ok(None), "sim shutdown"),
            Ok(())
        );
        let held = allowed_by("emulator-6556", Ok(Some(somebody(4242))), "sim shutdown")
            .expect_err("held");
        assert!(
            held.contains("emulator-6556 is held by pid 4242 (`smix run flow.yaml`)")
                && held.contains("nothing was ended"),
            "{held}"
        );
        let unread = allowed_by(
            "emulator-6556",
            Err(holder::HolderUnreadable {
                device: "emulator-6556".into(),
                why: "the process table did not answer".into(),
                ledger: None,
                pid: Some(4242),
            }),
            "sim shutdown",
        )
        .expect_err("a holder that was not read is not nobody");
        assert!(
            unread.contains("sim shutdown stopped: cannot tell who holds emulator-6556")
                && unread.contains("the process table did not answer")
                && unread.contains("nothing was ended"),
            "{unread}"
        );
    }

    fn ledger(rows: Vec<Resource>) -> Lease {
        Lease {
            device_id: "emulator-6556".into(),
            holder: somebody(1),
            acquired_at: String::new(),
            heartbeat_at: String::new(),
            resources: rows.into_iter().map(smix_lease::Row::Known).collect(),
        }
    }

    fn emulator(avd: &str, proc: Option<ProcIdentity>) -> Resource {
        Resource::Emulator {
            avd: avd.into(),
            console_log: None,
            proc,
        }
    }

    #[test]
    fn only_a_boot_by_smix_with_the_process_of_this_avd_is_a_record() {
        let ours = Resource::Booted { by_us: true };
        let found = Resource::Booted { by_us: false };
        let p = somebody(77);
        let both = ledger(vec![ours.clone(), emulator("phone", Some(p.clone()))]);
        assert_eq!(started_by_smix(&both, "phone"), Some(&p));
        // the row of another AVD, a name this one is a prefix of included
        assert_eq!(started_by_smix(&both, "phone_2"), None);
        assert_eq!(started_by_smix(&both, "pho"), None);
        // found running, not started
        let adopted = ledger(vec![found, emulator("phone", Some(p.clone()))]);
        assert_eq!(started_by_smix(&adopted, "phone"), None);
        // a row that kept no process
        let old = ledger(vec![ours.clone(), emulator("phone", None)]);
        assert_eq!(started_by_smix(&old, "phone"), None);
        // the process without the boot
        let unbooted = ledger(vec![emulator("phone", Some(p))]);
        assert_eq!(started_by_smix(&unbooted, "phone"), None);
    }

    /// A boot cut before its process was recorded leaves the AVD's name alone.
    #[test]
    fn a_record_of_only_an_avd_is_of_no_other_avd() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let with = |avd: &str| {
            let row = emulator(avd, None);
            smix_lease::store::add_resource(&leases, "emulator-6556", row).expect("a row");
            may_be_recorded("emulator-6556", &leases, |_| runs())
        };
        assert_eq!(with("phone"), Ok(()));
        assert!(
            matches!(with("tablet"), Err(NotOurs::Another(why)) if why.contains("pid 7")),
            "another AVD"
        );
        let unread = may_be_recorded("emulator-6556", &leases, |_| Err("no table".into()));
        assert_eq!(unread, Err(NotOurs::Unread("no table".into())));
        let nobody = may_be_recorded("emulator-6556", &leases, |_| Ok(None));
        assert_eq!(nobody, Ok(()));
    }

    #[test]
    fn the_recorded_process_is_the_same_pid_with_the_same_start() {
        let recorded = somebody(77);
        let probe = |pid_exists, identity_matches| smix_lease::HolderProbe {
            pid_exists,
            identity_matches,
        };
        assert!(is_the_recorded(77, &recorded, probe(true, true)));
        assert!(!is_the_recorded(78, &recorded, probe(true, true)));
        assert!(!is_the_recorded(77, &recorded, probe(true, false)));
        assert!(!is_the_recorded(77, &recorded, probe(false, false)));
    }
}
