//! The probing half: which runner sockets are open on this machine.

use super::Listener;

/// Every smix runner socket this machine is holding open.
///
/// One `lsof` over all listening TCP sockets, then a filter: a socket
/// counts when the process holding it is running out of a simulator's
/// container path, which is what makes it *this* device's runner rather
/// than any other program on the port. `udid_from_device_path` already
/// carried that judgement for the teardown guard; this is the same
/// judgement asked machine-wide instead of one port at a time.
///
/// The session pid is looked up separately, and its absence means "no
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
    let mut not_asked = Vec::new();
    let out = match std::process::Command::new("lsof")
        .args(smix_target::port_owner::socket_lsof_args(&[
            "-iTCP",
            "-sTCP:LISTEN",
            "-FpPn",
        ]))
        .output()
    {
        Ok(out) => out,
        Err(e) => {
            return Survey {
                listeners: Vec::new(),
                not_asked: vec![format!(
                    "`lsof` could not be run ({e}), so which runners are listening was not read"
                )],
            };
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
                "`pgrep` could not be run ({e}), so which session drives each runner was not read"
            ));
            Vec::new()
        }
    };
    let sessions: Vec<(u32, String)> = session_pids
        .into_iter()
        .filter_map(|p| crate::runner::pid_command(p).ok().flatten().map(|c| (p, c)))
        .collect();

    let mut out_rows: Vec<Listener> = Vec::new();
    for (app_pid, port) in found {
        let Ok(Some(cmd)) = crate::runner::pid_command(app_pid) else {
            continue;
        };
        let Some(device_id) = crate::runner::udid_from_device_path(&cmd) else {
            continue;
        };
        let session_pid = sessions
            .iter()
            .find(|(_, c)| crate::runner::xcodebuild_drives_udid(c, &device_id))
            .map(|(p, _)| *p);
        if out_rows
            .iter()
            .any(|l| l.port == port && l.device_id == device_id)
        {
            continue;
        }
        out_rows.push(Listener {
            port,
            device_id,
            app_pid,
            session_pid,
        });
    }
    out_rows.sort_by_key(|l| (l.port, l.device_id.clone()));
    Survey {
        listeners: out_rows,
        not_asked,
    }
}

fn pgrep_f(pattern: &str) -> std::io::Result<Vec<u32>> {
    let out = smix_lease::query::query(std::process::Command::new("pgrep").args(["-f", pattern]))?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect())
}
