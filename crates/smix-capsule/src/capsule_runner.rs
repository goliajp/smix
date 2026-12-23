//! Which runner a capsule was brought up with, as its record names it.
//!
//! The record is `capsules/<UDID>.json` beside the device ledgers. A runner
//! restarted by a cycle is the same capsule's, so the cycle writes its new
//! process there; one that anybody else brought up is not.

use std::io::Write;
use std::path::{Path, PathBuf};

use smix_lease::ProcIdentity;
use smix_lease::store::LeaseDir;

use crate::runner_rows::{pid_and_start, same_process};
use crate::runner_state::{Lookup, find_recorded};

/// The field of a capsule's record that names its runner.
const RUNNER: &str = "runner";

/// A runner that runs on a simulator, and what the ledger knows of whose it is.
#[derive(Debug, Clone)]
pub struct LiveRunner {
    /// Its process on this machine.
    pub proc: ProcIdentity,
    port: u16,
    /// The checkout its log is under.
    checkout: Option<PathBuf>,
    /// The process the ledger names as the device's, since when, and whether
    /// it still runs.
    holder: (ProcIdentity, String, bool),
}

impl std::fmt::Display for LiveRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (holder, since, runs) = &self.holder;
        write!(
            f,
            "the runner on port {} ({}), ",
            self.port,
            pid_and_start(&self.proc)
        )?;
        if holder.cmd.is_empty() {
            f.write_str("brought up by nobody the ledger names, ")?;
        } else {
            write!(
                f,
                "of `{}` (pid {}, on the device since {since}, {}), ",
                holder.cmd,
                holder.pid,
                if *runs { "still running" } else { "ended" }
            )?;
        }
        match &self.checkout {
            Some(at) => write!(f, "in the checkout {}", at.display()),
            None => f.write_str("from a checkout that is not known"),
        }
    }
}

/// The runner the ledger records on `udid`, when it runs.
///
/// # Errors
///
/// The ledger, or whether that process runs, was not read.
pub fn live_runner(leases: &LeaseDir, udid: &str) -> Result<Option<LiveRunner>, String> {
    let Some(recorded) = find_recorded(leases, Lookup::Device(udid)).map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let runs = |proc: &ProcIdentity| {
        smix_lease::holder::probe_checked(proc)
            .map(|probe| probe.identity_matches)
            .map_err(|e| {
                let pid = proc.pid;
                format!("whether pid {pid}, recorded on {udid}, is running was not read: {e}")
            })
    };
    if !runs(&recorded.proc)? {
        return Ok(None);
    }
    let holder = recorded.lease.holder;
    let holds = runs(&holder)?;
    let log = recorded.state.log;
    Ok(Some(LiveRunner {
        proc: recorded.proc,
        port: recorded.state.port,
        // `<checkout>/.smix/runner/<log>`
        checkout: log.and_then(|log| {
            let store = log.ancestors().find(|at| at.ends_with(".smix"))?;
            store.parent().map(Path::to_path_buf)
        }),
        holder: (holder, recorded.lease.acquired_at, holds),
    }))
}

/// Whether the runner that runs is the one a capsule's record names.
#[must_use]
pub fn is_the_capsule_s(recorded: Option<&ProcIdentity>, live: &LiveRunner) -> bool {
    recorded.is_some_and(|recorded| same_process(recorded, &live.proc))
}

/// Put `bytes` at `path`, on disk before this returns. A writer that dies
/// leaves what was there whole.
///
/// # Errors
///
/// The directory or the file was not written.
pub fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::create_dir_all(dir)?;
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

fn record_of(leases: &LeaseDir, udid: &str) -> Option<PathBuf> {
    let machine = leases.path().parent()?;
    Some(machine.join("capsules").join(format!("{udid}.json")))
}

/// A cycle ended the runner `was` on `udid` and started `now`: a capsule
/// whose record names the first names the second from here on.
///
/// # Errors
///
/// The record is there and was not read or written.
pub(crate) fn restarted(
    leases: &LeaseDir,
    udid: &str,
    was: &ProcIdentity,
    now: &ProcIdentity,
) -> Result<(), String> {
    let Some(path) = record_of(leases, udid) else {
        return Ok(());
    };
    let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(said(&e)),
    };
    let mut record: serde_json::Value = serde_json::from_str(&text).map_err(|e| said(&e))?;
    let named: Option<ProcIdentity> =
        serde_json::from_value(record[RUNNER].clone()).map_err(|e| said(&e))?;
    if !named.is_some_and(|named| same_process(&named, was)) {
        return Ok(());
    }
    record[RUNNER] = serde_json::to_value(now).map_err(|e| said(&e))?;
    let json = serde_json::to_vec_pretty(&record).map_err(|e| said(&e))?;
    replace_file(&path, &json).map_err(|e| said(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32) -> ProcIdentity {
        ProcIdentity {
            pid,
            started_at: format!("start of {pid}"),
            ..smix_lease::store::identify_self()
        }
    }

    #[test]
    fn a_runner_is_said_to_be_whose_the_ledger_says() {
        use smix_lease::Resource;
        use smix_lease::store::{add_resource, set_holder};
        let machine = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(machine.path().join("leases"));
        let me = smix_lease::store::identify_self();
        let row = |log: Option<&str>| Resource::Runner {
            port: 22_081,
            proc: me.clone(),
            bundle: None,
            log: log.map(str::to_string),
        };
        assert!(live_runner(&leases, "U").expect("read").is_none());
        add_resource(&leases, "U", row(Some("/made-up/tree/.smix/runner/a.log"))).expect("a row");
        let said = |leases: &LeaseDir| {
            let live = live_runner(leases, "U").expect("read").expect("it runs");
            assert!(is_the_capsule_s(Some(&me), &live) && !is_the_capsule_s(None, &live));
            live.to_string()
        };
        let whole = said(&leases);
        for part in [
            format!("port 22081 (pid {}, started {})", me.pid, me.started_at),
            format!("of `{}` (pid {}, on the device since ", me.cmd, me.pid),
            "still running".into(),
            "in the checkout /made-up/tree".into(),
        ] {
            assert!(whole.contains(&part), "{part:?} missing from {whole}");
        }
        set_holder(&leases, "U", process(7)).expect("a holder that ended");
        add_resource(&leases, "U", row(None)).expect("a row");
        let less = said(&leases);
        assert!(less.contains(", ended)"), "{less}");
        assert!(
            less.ends_with("from a checkout that is not known"),
            "{less}"
        );
    }

    #[test]
    fn a_restarted_runner_is_named_only_in_the_record_that_named_the_one_before() {
        let machine = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(machine.path().join("leases"));
        let (was, now, other) = (process(7), process(8), process(9));
        restarted(&leases, "U", &was, &now).expect("no capsule, nothing to say");
        assert!(!machine.path().join("capsules").exists());

        let path = record_of(&leases, "U").expect("a place");
        let named = || -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON")
        };
        let write = |runner: &ProcIdentity| {
            let record = serde_json::json!({ "udid": "U", "runner": runner });
            replace_file(&path, record.to_string().as_bytes()).expect("write");
        };
        write(&other);
        restarted(&leases, "U", &was, &now).expect("another's capsule");
        assert_eq!(named()["runner"]["pid"], 9);
        write(&was);
        restarted(&leases, "U", &was, &now).expect("its own");
        assert_eq!(named()["runner"]["pid"], 8);
        assert_eq!(named()["udid"], "U");

        std::fs::write(&path, "not JSON").expect("damage it");
        assert!(restarted(&leases, "U", &was, &now).is_err());
    }
}
