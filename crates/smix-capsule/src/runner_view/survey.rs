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
    let sessions = with_commands(
        session_pids.into_iter().map(|p| (p, ())).collect(),
        crate::runner::pid_command,
        "whether it is a runner's session",
        &mut not_asked,
    );
    let holders = with_commands(
        found,
        crate::runner::pid_command,
        "whether the socket it holds is a runner's",
        &mut not_asked,
    );

    let mut out_rows: Vec<Listener> = Vec::new();
    for (app_pid, port, cmd) in holders {
        let Some(device_id) = crate::runner::udid_from_device_path(&cmd) else {
            continue;
        };
        let session_pid = sessions
            .iter()
            .find(|(_, (), c)| crate::runner::xcodebuild_drives_udid(c, &device_id))
            .map(|(p, (), _)| *p);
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

/// Each pid still running, with what came beside it and its command line.
/// A pid that is gone is left out; one the process table could not answer
/// for is said in `not_asked`, since it was not found to be anything.
fn with_commands<T>(
    pids: Vec<(u32, T)>,
    command_of: impl Fn(u32) -> Result<Option<String>, String>,
    what: &str,
    not_asked: &mut Vec<String>,
) -> Vec<(u32, T, String)> {
    let mut out = Vec::new();
    for (pid, beside) in pids {
        match command_of(pid) {
            Ok(Some(cmd)) => out.push((pid, beside, cmd)),
            Ok(None) => {}
            Err(e) => not_asked.push(format!("{e}, so {what} was not read")),
        }
    }
    out
}

fn pgrep_f(pattern: &str) -> std::io::Result<Vec<u32>> {
    let out = smix_lease::query::query(std::process::Command::new("pgrep").args(["-f", pattern]))?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::with_commands;

    #[test]
    fn a_pid_the_process_table_cannot_answer_for_is_said_and_not_dropped() {
        let mut not_asked = Vec::new();
        let read = with_commands(
            vec![(1, 22087_u16), (2, 22088), (3, 22089)],
            |pid| match pid {
                1 => Ok(Some("SmixRunner".to_string())),
                2 => Ok(None),
                _ => Err(format!("cannot read pid {pid}: ps did not start")),
            },
            "whether the socket it holds is a runner's",
            &mut not_asked,
        );
        assert_eq!(read, vec![(1, 22087, "SmixRunner".to_string())]);
        assert_eq!(
            not_asked,
            vec![
                "cannot read pid 3: ps did not start, so whether the socket it holds is a \
                 runner's was not read"
                    .to_string()
            ]
        );
    }
}
