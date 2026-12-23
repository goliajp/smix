//! Noticing a device that left, and reading back the ones that did.
//!
//! The judgement is in `smix_lease::vanish`, pure. This is the I/O around
//! it: ask adb and simctl what is here, compare every ledger, keep what
//! left, and say so once.

use smix_lease::store::{self, LeaseDir};
use smix_lease::vanish::{self, AdbDevice, LiveDevices, Presence, Vanished};

/// How much of a dead emulator's console to keep with its departure.
///
/// The last screenful: enough to hold a qemu fatal line and the few that
/// led to it, not so much that one departure drowns the history.
const CONSOLE_TAIL_LINES: usize = 20;

/// Compare every ledger with what the machine says is here, and keep a
/// record of each device that is gone.
///
/// Called before the `run`, `runner`, `sim` and `lease` verbs — the
/// commands that touch devices — so a departure is noticed by the next
/// one of them, whoever runs it. A failure here does not stop the verb
/// the user asked for, and it is not swallowed either: it is said.
pub async fn notice(noticed_by: &str) {
    let Ok(leases) = smix_capsule::runner::machine_leases() else {
        // No machine directory means no ledgers to compare; the verb
        // itself says so if it needs one.
        return;
    };
    let ids = match crate::ledger_walk::device_ids(&leases) {
        Ok(ids) => ids,
        Err(e) => {
            eprintln!("warning: could not check which devices are still here: {e}");
            return;
        }
    };
    if ids.is_empty() {
        return;
    }
    let (live, unread) = ask_what_is_here(&ids).await;
    let not_checked = [
        ("simulators", "simctl", unread.simulators),
        ("Android devices", "adb", unread.android),
    ];
    for (devices, tool, why) in not_checked {
        if let Some(why) = why {
            eprintln!(
                "warning: could not check whether the {devices} this machine has ledgers \
                 for are still here: {tool} could not list them ({why})"
            );
        }
    }
    for (id, why) in &unread.emulators {
        eprintln!("warning: could not check whether {id} is still here: {why}");
    }
    let told = |id: &String| !unread.emulators.iter().any(|(of, _)| of == id);
    for id in ids.into_iter().filter(told) {
        if let Err(e) = notice_one(&leases, &id, &live, noticed_by) {
            eprintln!("warning: could not check whether {id} is still here: {e}");
        }
    }
}

fn notice_one(
    leases: &LeaseDir,
    id: &str,
    live: &LiveDevices,
    noticed_by: &str,
) -> Result<(), store::LeaseError> {
    let facts = store::collect_facts(leases, id)?;
    let Some(held) = &facts.existing else {
        return Ok(());
    };
    let Presence::Gone { slot_now } = vanish::presence(&held.lease, live) else {
        return Ok(());
    };
    let console_log = held.lease.known_resources().find_map(|r| match r {
        smix_lease::Resource::Emulator { console_log, .. } => console_log.clone(),
        _ => None,
    });
    let tail = console_log.as_deref().map(console_tail).unwrap_or_default();
    let v = vanish::vanished_from(held, slot_now, &store::now_rfc3339(), noticed_by, tail);
    if vanish::record(leases, &v)? {
        eprintln!(
            "note: {} — recorded; `smix lease history` has it",
            one_line(&v)
        );
    }
    Ok(())
}

/// The verbs that touch devices, before which the ledgers are compared
/// with what is here.
pub(crate) fn noticed_before(cmd: &crate::Cmd) -> bool {
    use crate::Cmd;
    match cmd {
        Cmd::Sim { .. } | Cmd::Runner { .. } | Cmd::Lease { .. } | Cmd::Run(..) => true,
        Cmd::Status { .. }
        | Cmd::Cleanup { .. }
        | Cmd::Doctor { .. }
        | Cmd::Bench { .. }
        | Cmd::Diagnostic { .. }
        | Cmd::Down { .. }
        | Cmd::Guard { .. }
        | Cmd::Record { .. }
        | Cmd::Capsule { .. }
        | Cmd::Tap(..)
        | Cmd::Find(..)
        | Cmd::WaitFor(..)
        | Cmd::Fill(..)
        | Cmd::Clear(..)
        | Cmd::PressKey(..)
        | Cmd::Swipe(..)
        | Cmd::Pinch(..)
        | Cmd::RotateCrown(..)
        | Cmd::LongPress(..)
        | Cmd::Drag(..)
        | Cmd::Hover(..)
        | Cmd::WindowSize(..)
        | Cmd::Scroll(..)
        | Cmd::HideKeyboard(..)
        | Cmd::Tree(..)
        | Cmd::Describe(..)
        | Cmd::SystemPopups { .. }
        | Cmd::SystemPopupAction { .. }
        | Cmd::Migrate { .. }
        | Cmd::Annotate { .. }
        | Cmd::Authoring { .. } => false,
    }
}

/// What adb and simctl say is here. Each is asked only when a ledger
/// names a device of its kind; each answers `None` when it could not be
/// asked, which `presence` reads as "cannot tell", never as "gone".
/// Beside them, what stopped each: [`notice`] says it, once a command.
pub(crate) async fn ask_what_is_here(ids: &[String]) -> (LiveDevices, Unread) {
    let wants_apple = ids.iter().any(|id| smix_simctl::registry::is_udid(id));
    let wants_adb = ids.iter().any(|id| !smix_simctl::registry::is_udid(id));
    let (adb, android) = if wants_adb {
        listed_by_adb()
    } else {
        (None, None)
    };
    let adb = adb.map(|ds| {
        ds.into_iter()
            .map(|d| {
                // judged present on its serial alone, which is said
                if let Some(why) = d.name_unread.filter(|_| ids.contains(&d.serial)) {
                    eprintln!(
                        "warning: whether {} is still the AVD its ledger names \
                             could not be checked: {why}",
                        d.serial
                    );
                }
                AdbDevice {
                    serial: d.serial,
                    avd: d.avd,
                }
            })
            .collect()
    });
    let (simulators, unread) = if wants_apple {
        match crate::host_view::simulators().await {
            Ok(ds) => {
                let on = ds.iter().map(|d| (d.udid.clone(), d.state == "Booted"));
                (Some(on.collect()), None)
            }
            Err(e) => (None, Some(e)),
        }
    } else {
        (None, None)
    };
    let off_adb = consoles_off_adb(ids, adb.as_deref(), smix_adb::process_on, |port| {
        smix_adb::server::console_avd_name(port).ok()
    });
    let live = LiveDevices {
        adb,
        simulators,
        consoles: off_adb.here,
    };
    let simulators = unread.map(ToString::to_string);
    (
        live,
        Unread {
            simulators,
            android,
            emulators: off_adb.unread,
        },
    )
}

/// What stopped simctl and adb from giving their lists, in their words.
pub(crate) struct Unread {
    simulators: Option<String>,
    android: Option<String>,
    /// The emulators adb did not list and that cannot be told, with why.
    emulators: Vec<(String, String)>,
}

/// The devices adb lists, or what stopped it; neither on a machine with no
/// adb, which can tell nothing of the devices it had. A list that was not
/// read is not asked for again by this command.
fn listed_by_adb() -> (Option<Vec<smix_adb::ListedDevice>>, Option<String>) {
    let host = crate::host::host();
    if let Some(why) = host.adb_unread() {
        return (None, Some(why.to_string()));
    }
    match smix_adb::AdbClient::new().listed_devices() {
        Ok(listed) => (Some(listed), None),
        Err(e) if e.is_absent() => (None, None),
        Err(e) => (None, Some(host.adb_gave_no_list(e).to_string())),
    }
}

/// The ledgers' emulators adb did not list.
#[derive(Debug, PartialEq, Eq)]
struct OffAdb {
    /// Here all the same, with the AVD: the process runs, or the console
    /// answers.
    here: Vec<(String, String)>,
    /// Whether it has gone cannot be told, and why: the process table was
    /// not read, and its console does not answer.
    unread: Vec<(String, String)>,
}

/// Which of the ledgers' emulators adb did not list are here. Asked only
/// when adb could be asked: with no list there is nothing to fill in.
fn consoles_off_adb(
    ids: &[String],
    adb: Option<&[AdbDevice]>,
    process_on: impl Fn(&str) -> Result<Option<smix_adb::EmulatorProcess>, String>,
    console_avd: impl Fn(u16) -> Option<String>,
) -> OffAdb {
    let (mut here, mut unread) = (Vec::new(), Vec::new());
    for id in ids {
        let port = id.strip_prefix("emulator-").and_then(|p| p.parse().ok());
        let (Some(adb), Some(port)) = (adb, port) else {
            continue;
        };
        if adb.iter().any(|d| &d.serial == id) {
            continue;
        }
        let avd = match (process_on(id), console_avd(port)) {
            (Ok(Some(process)), _) => process.avd,
            (Ok(None) | Err(_), Some(avd)) => avd,
            (Ok(None), None) => continue,
            (Err(why), None) => {
                unread.push((id.clone(), why));
                continue;
            }
        };
        here.push((id.clone(), avd));
    }
    OffAdb { here, unread }
}

/// The last lines of a console log, or a line saying why there are none.
fn console_tail(path: &str) -> Vec<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let lines: Vec<&str> = text.lines().collect();
            let from = lines.len().saturating_sub(CONSOLE_TAIL_LINES);
            lines[from..].iter().map(|l| (*l).to_string()).collect()
        }
        Err(e) => vec![format!("(the console log {path} could not be read: {e})")],
    }
}

/// One departure in one line: what, when, whose.
fn one_line(v: &Vanished) -> String {
    let what = match &v.avd {
        Some(avd) => format!("{} (AVD {avd})", v.device_id),
        None => v.device_id.clone(),
    };
    let slot = match &v.slot_now {
        Some(other) => format!("; its port now answers for `{other}`"),
        None => String::new(),
    };
    let holder = if v.holder_alive {
        "still running"
    } else {
        "no longer running"
    };
    format!(
        "{what} left without smix hearing about it{slot}. Last heard from at {}, \
         held by pid {} (`{}`, {holder}){}",
        v.last_heartbeat,
        v.holder.pid,
        smix_lease::store::redacted(&v.holder.cmd),
        if v.booted_by_smix {
            "; smix booted it"
        } else {
            ""
        }
    )
}

/// `smix lease history`.
pub fn print_history(leases: &LeaseDir, json: bool) -> Result<(), crate::CliError> {
    let kept = vanish::history(leases).map_err(|e| crate::CliError::host(e.to_string()))?;
    if json {
        crate::outcome::print_read(true, &crate::outcome::fields!({ "departures": kept }));
        return Ok(());
    }
    if kept.is_empty() {
        println!(
            "no device has left without smix hearing about it (history: {})",
            leases.path().join(vanish::HISTORY_FILE).display()
        );
        return Ok(());
    }
    for v in &kept {
        println!("{}  noticed by `{}`", v.noticed_at, v.noticed_by);
        println!("  {}", one_line(v));
        if let Some(log) = &v.console_log {
            println!("  console: {log}");
        }
        for line in &v.console_tail {
            println!("    | {line}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An emulator adb does not list has gone only when its process was
    /// looked for and its console was asked.
    #[test]
    fn an_emulator_nothing_could_be_read_of_is_not_gone() {
        const ID: &str = "emulator-6700";
        let process = smix_adb::EmulatorProcess {
            pid: 7,
            avd: "phone".into(),
            port: Some("6700".into()),
        };
        let unread = || Err("the process table was not read".to_string());
        let here = |avd: &str| OffAdb {
            here: vec![(ID.to_string(), avd.to_string())],
            unread: Vec::new(),
        };
        let gone = || OffAdb {
            here: Vec::new(),
            unread: Vec::new(),
        };
        let cannot_be_told = OffAdb {
            here: Vec::new(),
            unread: vec![(ID.to_string(), "the process table was not read".to_string())],
        };
        let rows = [
            (Ok(Some(process)), None, here("phone")),
            (Ok(None), Some("tablet"), here("tablet")),
            (Ok(None), None, gone()),
            (unread(), Some("tablet"), here("tablet")),
            (unread(), None, cannot_be_told),
        ];
        let mut walked = 0;
        for (process, console, want) in rows {
            let said = consoles_off_adb(
                &[ID.to_string()],
                Some(&[]),
                |_| process.clone(),
                |_| console.map(str::to_string),
            );
            assert_eq!(said, want, "{process:?}, {console:?}");
            walked += 1;
        }
        assert_eq!(walked, 5);
    }

    #[test]
    fn the_device_verbs_compare_the_ledgers_first_and_the_others_do_not() {
        let noticed = |args: &[&str]| {
            let cli = crate::args::parsed::cli(std::iter::once("smix").chain(args.iter().copied()))
                .unwrap_or_else(|e| panic!("{args:?}: {e}"));
            noticed_before(&cli.cmd)
        };
        for args in [
            &["run", "--device", "a", "f.yaml"][..],
            &[
                "runner",
                "up",
                "--device",
                "qip-01",
                "--platform",
                "android",
            ],
            &["sim", "list"],
            &["lease", "status", "--scope", "insight"],
        ] {
            assert!(noticed(args), "{args:?} should compare the ledgers first");
        }
        for args in [
            &["tap", "id:x", "--runner-port", "22100"][..],
            &["tree", "--device", "sim-a"],
            &["status"],
        ] {
            assert!(!noticed(args), "{args:?} should not compare the ledgers");
        }
    }

    #[test]
    fn a_missing_console_log_says_so_instead_of_leaving_nothing() {
        let tail = console_tail("/nonexistent/smix-console-for-a-test.log");
        assert_eq!(tail.len(), 1);
        assert!(tail[0].contains("could not be read"), "{tail:?}");
    }

    #[test]
    fn a_long_console_keeps_only_its_last_lines() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("c.log");
        let text: String = (0..50).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&path, text).expect("write");
        let tail = console_tail(&path.to_string_lossy());
        assert_eq!(tail.len(), CONSOLE_TAIL_LINES);
        assert_eq!(tail.last().map(String::as_str), Some("line 49"));
    }
}
