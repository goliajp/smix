//! The probing half: which runner sockets are open on this machine.

use super::Listener;
use super::session::{Candidate, Processes, Record, Runner};
use smix_lease::procinfo;
use smix_lease::store::{self, LeaseDir};

/// Every smix runner socket this machine is holding open.
///
/// One `lsof` over all listening TCP sockets, then a filter: a socket
/// counts when the process holding it is running out of a simulator's
/// container path, which is what makes it *this* device's runner rather
/// than any other program on the port. `udid_from_device_path` already
/// carried that judgement for the teardown guard; this is the same
/// judgement asked machine-wide instead of one port at a time.
///
/// The session is looked up separately, and [`super::Session::NotFound`] means "no
/// `xcodebuild` here answers for that device" rather than "there is
/// none": a session that has exited leaves its runner serving, which is
/// the ordinary state after `runner up` returns.
#[must_use]
pub fn listeners() -> Vec<Listener> {
    survey().listeners
}

/// What [`survey`] found, and what it could not ask.
#[derive(Debug, Default)]
pub struct Survey {
    /// Every runner socket found.
    pub listeners: Vec<Listener>,
    /// One sentence per tool that could not be run, naming it. A tool
    /// that did not run found nothing, which is not "nothing is there".
    pub not_asked: Vec<String>,
}

/// [`listeners`], with the tools that could not be run said beside them.
#[must_use]
pub fn survey() -> Survey {
    survey_with_session_starts().0
}

pub(crate) fn survey_with_session_starts() -> (Survey, Vec<(u32, i64)>) {
    let mut not_asked = Vec::new();
    let out = match read_output(
        std::process::Command::new("lsof")
            .args(smix_target::port_owner::socket_lsof_args(&[
                "-iTCP",
                "-sTCP:LISTEN",
                "-FpPn",
            ]))
            .output(),
    ) {
        Ok(out) => out,
        Err(e) => {
            return (
                Survey {
                    listeners: Vec::new(),
                    not_asked: vec![format!(
                        "`lsof` {e}, so which runners are listening was not read"
                    )],
                },
                Vec::new(),
            );
        }
    };
    // `-F` output is one field per line, tagged by its first character:
    // `p<pid>` opens a process, `n<name>` gives an address per socket.
    let text = String::from_utf8_lossy(&out.stdout);
    let mut found: Vec<(u32, u16)> = Vec::new();
    let mut pid: Option<u32> = None;
    for line in text.lines() {
        match line.as_bytes().first() {
            Some(b'p') => pid = line[1..].parse().ok(),
            Some(b'n') => {
                if let Some(p) = pid
                    && let Some(port) = line.rsplit(':').next().and_then(|s| s.parse::<u16>().ok())
                {
                    found.push((p, port));
                }
            }
            _ => {}
        }
    }

    let session_pids = match pgrep_f("xcodebuild.*SmixRunner") {
        Ok(pids) => pids,
        Err(e) => {
            not_asked.push(format!(
                "`pgrep` {e}, so which session drives each runner was not read"
            ));
            Vec::new()
        }
    };
    let (read, unread_candidates) = each_read(
        session_pids.into_iter().map(|p| (p, ())).collect(),
        candidate,
        "whether it is a runner's session",
    );
    let (holders, unread_holders) = each_read(
        found,
        |pid| Ok(crate::runner::pid_command(pid)?.zip(app_start(pid).transpose())),
        "whether the socket it holds is a runner's",
    );
    let seen = Processes {
        runners: runners(holders),
        candidates: read.into_iter().map(|(_, (), c)| c).collect(),
        unread_holders: unread_holders.into_iter().map(|(_, why)| why).collect(),
        unread_candidates,
    };
    not_asked.extend(seen.unread_candidates.iter().map(|(_, why)| why.clone()));
    not_asked.extend(seen.unread_holders.iter().cloned());

    // the ledger after the processes: a session is recorded once it runs
    let mut out_rows: Vec<Listener> = seen
        .runners
        .iter()
        .map(|r| Listener {
            port: r.port,
            device_id: r.device_id.clone(),
            app_pid: r.app_pid,
            session: seen.session_of(r, &recorded(&r.device_id)),
        })
        .collect();
    out_rows.sort_by_key(|l| (l.port, l.device_id.clone()));
    let starts = seen.candidates.iter().map(|c| (c.pid, c.started)).collect();
    (
        Survey {
            listeners: out_rows,
            not_asked,
        },
        starts,
    )
}

/// A socket holder's command line, and when it started or why that was
/// not read.
type Holder = (String, Result<i64, String>);

/// The holders that are a runner app, one for a port of a device.
fn runners(holders: Vec<(u32, u16, Holder)>) -> Vec<Runner> {
    let mut out: Vec<Runner> = Vec::new();
    for (app_pid, port, (cmd, started)) in holders {
        let Some(device_id) = crate::runner::udid_from_device_path(&cmd) else {
            continue;
        };
        if out
            .iter()
            .any(|r| r.port == port && r.device_id == device_id)
        {
            continue;
        }
        out.push(Runner {
            port,
            device_id,
            app_pid,
            started,
        });
    }
    out
}

/// Pids the process table could not answer for, and why.
type Unread = Vec<(u32, String)>;

/// Each pid still running, with what came beside it and what was read of
/// it; and each the process table could not answer for, with why, since it
/// was not found to be anything. A pid that is gone is in neither.
fn each_read<T, C>(
    pids: Vec<(u32, T)>,
    read: impl Fn(u32) -> Result<Option<C>, String>,
    what: &str,
) -> (Vec<(u32, T, C)>, Unread) {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    for (pid, beside) in pids {
        match read(pid) {
            Ok(Some(seen)) => out.push((pid, beside, seen)),
            Ok(None) => {}
            Err(e) => unread.push((pid, format!("{e}, so {what} was not read"))),
        }
    }
    (out, unread)
}

fn candidate(pid: u32) -> Result<Option<Candidate>, String> {
    let unread = |e| format!("cannot read pid {pid}: {e}");
    let args = procinfo::args(pid).map_err(unread)?;
    let parent = procinfo::parent(pid).map_err(unread)?;
    let started = procinfo::started(pid).map_err(unread)?;
    let facts = procinfo::facts(pid).map_err(unread)?;
    let (Some(args), Some(parent), Some(started), Some(facts)) = (args, parent, started, facts)
    else {
        return Ok(None);
    };
    Ok(Some(Candidate {
        pid,
        parent,
        args,
        started,
        started_at: facts.started_at,
    }))
}

/// When the app at `pid` started; `None` when it is gone.
fn app_start(pid: u32) -> Result<Option<i64>, String> {
    procinfo::started(pid)
        .map_err(|e| format!("when the runner's app (pid {pid}) started was not read: {e}"))
}

/// The runners the ledger of `device` records, or why they were not read.
fn recorded(device: &str) -> Result<Vec<Record>, String> {
    let unread = |e| format!("the device ledger of {device} was not read: {e}");
    let leases = LeaseDir::machine()
        .ok_or_else(|| unread("neither HOME nor XDG_DATA_HOME is set".to_string()))?;
    let mut out = Vec::new();
    for id in leases.device_ids().map_err(|e| unread(e.to_string()))? {
        if !id.eq_ignore_ascii_case(device) {
            continue;
        }
        let lease = store::read(&leases, &id).map_err(|e| unread(e.to_string()))?;
        for row in lease.iter().flat_map(smix_lease::Lease::known_resources) {
            if let smix_lease::Resource::Runner { port, proc, .. } = row {
                out.push(Record {
                    port: *port,
                    pid: proc.pid,
                    started_at: proc.started_at.clone(),
                });
            }
        }
    }
    Ok(out)
}

fn pgrep_f(pattern: &str) -> Result<Vec<u32>, String> {
    let out = read_output(smix_lease::query::query(
        std::process::Command::new("pgrep").args(["-f", pattern]),
    ))?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect())
}

fn read_output(run: std::io::Result<std::process::Output>) -> Result<std::process::Output, String> {
    let out = run.map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            format!("could not be run ({e})")
        }
        _ => format!("did not answer ({e})"),
    })?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success()
        || (out.status.code() == Some(1) && out.stdout.is_empty() && stderr.trim().is_empty())
    {
        return Ok(out);
    }
    Err(format!(
        "did not answer ({}: {})",
        out.status,
        stderr.trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::{each_read, read_output};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    fn probe(code: i32, stdout: &[u8], stderr: &[u8]) -> Output {
        Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        }
    }

    #[test]
    fn process_queries_distinguish_no_match_from_unread_output() {
        assert!(read_output(Ok(probe(1, b"", b""))).is_ok());
        assert!(read_output(Ok(probe(0, b"p4100", b""))).is_ok());
        let lsof = read_output(Ok(probe(1, b"", b"lsof: permission denied"))).expect_err("unread");
        assert!(lsof.contains("permission denied"), "{lsof}");
        let pgrep = read_output(Ok(probe(2, b"", b"pgrep: syntax error"))).expect_err("unread");
        assert!(pgrep.contains("exit status: 2"), "{pgrep}");
        assert!(pgrep.contains("syntax error"), "{pgrep}");
    }

    #[test]
    fn a_pid_the_process_table_cannot_answer_for_is_said_and_not_dropped() {
        let (read, unread) = each_read(
            vec![(1, 22087_u16), (2, 22088), (3, 22089)],
            |pid| match pid {
                1 => Ok(Some("SmixRunner".to_string())),
                2 => Ok(None),
                _ => Err(format!("cannot read pid {pid}: ps did not start")),
            },
            "whether the socket it holds is a runner's",
        );
        assert_eq!(read, vec![(1, 22087, "SmixRunner".to_string())]);
        assert_eq!(
            unread,
            vec![(
                3,
                "cannot read pid 3: ps did not start, so whether the socket it holds is a \
                 runner's was not read"
                    .to_string()
            )]
        );
    }
}
