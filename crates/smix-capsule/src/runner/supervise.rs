use super::*;

/// Collect ±`context_size` lines surrounding the first occurrence of
/// `match_line` inside the log file. Best-effort: returns empty on
/// file-read failure, or on partial matches (log rotated between
/// trigger + read). Emitted inside the supervisor's `RunnerCycled` JSON
/// event so callers get cycle-cascade classification data without
/// needing a separate `grep` pass.
fn collect_log_context(log_path: &Path, match_line: &str, context_size: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(log_path) else {
        return Vec::new();
    };
    let trimmed = match_line.trim();
    let lines: Vec<&str> = text.lines().collect();
    let Some(idx) = lines.iter().position(|l| l.contains(trimmed)) else {
        return Vec::new();
    };
    let start = idx.saturating_sub(context_size);
    let end = (idx + context_size + 1).min(lines.len());
    lines[start..end].iter().map(|l| l.to_string()).collect()
}

pub(crate) fn spawn_supervisor(
    root: &Path,
    udid: &str,
    port: u16,
    runner_project: Option<&Path>,
) -> Result<u32, String> {
    let runner_dir = root.join(".smix/runner");
    std::fs::create_dir_all(&runner_dir).map_err(|e| format!("mkdir .smix/runner: {e}"))?;
    let log = runner_dir.join(format!("supervise-{udid}.log"));
    let log_file =
        std::fs::File::create(&log).map_err(|e| format!("create {}: {e}", log.display()))?;
    let log_err = log_file
        .try_clone()
        .map_err(|e| format!("clone supervise log handle: {e}"))?;

    let self_exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut cmd = std::process::Command::new(&self_exe);
    // The port is how the supervisor finds its runner. Without it the
    // supervisor read "the iOS runner" of the checkout, and with two
    // runners that was whichever came up last.
    cmd.arg("runner")
        .arg("supervise")
        .arg("--runner-port")
        .arg(port.to_string());
    if let Some(p) = runner_project {
        cmd.arg("--runner-project").arg(p);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(log_file)
        .stderr(log_err);
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let child = cmd.spawn().map_err(|e| format!("spawn supervise: {e}"))?;
    Ok(child.id())
}

const COOLDOWN: std::time::Duration = std::time::Duration::from_secs(60);
const STORM_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
const HEALTH_FAILURE_LIMIT: u32 = 3;

#[derive(Default)]
struct Supervisor {
    position: u64,
    carry: Vec<u8>,
    last_cycle: Option<std::time::Instant>,
    recent_cycles: Vec<std::time::Instant>,
    poll_count: u64,
    health_failures: u32,
}

impl Supervisor {
    fn probe_due(&mut self) -> bool {
        self.poll_count += 1;
        self.poll_count.is_multiple_of(20)
    }

    fn health_trigger(&mut self, healthy: bool) -> bool {
        if healthy {
            self.health_failures = 0;
            return false;
        }
        self.health_failures += 1;
        eprintln!(
            "supervise: /health unreachable ({}/{HEALTH_FAILURE_LIMIT})",
            self.health_failures
        );
        if self.health_failures == HEALTH_FAILURE_LIMIT {
            self.health_failures = 0;
            return true;
        }
        false
    }

    fn may_cycle(
        &mut self,
        now: std::time::Instant,
        trigger: &CycleTrigger,
    ) -> Result<bool, SuperviseError> {
        if self
            .last_cycle
            .is_some_and(|last| now.duration_since(last) < COOLDOWN)
        {
            eprintln!(
                "supervise: {} within {COOLDOWN:?} of last cycle — skipping (cooldown)",
                trigger.words()
            );
            return Ok(false);
        }
        self.recent_cycles
            .retain(|t| now.duration_since(*t) < STORM_WINDOW);
        if self.recent_cycles.len() >= 5 {
            return Err(SuperviseError::Storm {
                cycles: self.recent_cycles.len(),
                window: STORM_WINDOW,
                trigger: trigger.clone(),
            });
        }
        Ok(true)
    }

    fn cycled(&mut self, now: std::time::Instant) {
        self.last_cycle = Some(now);
        self.recent_cycles.push(now);
        self.position = 0;
        self.carry.clear();
    }

    fn markers(&mut self, log: &Path) -> Vec<String> {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut file) = std::fs::File::open(log) else {
            return Vec::new();
        };
        let Ok(meta) = file.metadata() else {
            return Vec::new();
        };
        let len = meta.len();
        if len < self.position {
            self.position = 0;
            self.carry.clear();
        }
        if len == self.position || file.seek(SeekFrom::Start(self.position)).is_err() {
            return Vec::new();
        }
        let mut added = Vec::new();
        let Ok(count) = file.take(len - self.position).read_to_end(&mut added) else {
            return Vec::new();
        };
        self.position += count as u64;
        self.carry.extend(added);
        let Some(end) = self.carry.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        let tail = self.carry.split_off(end + 1);
        let complete = std::mem::replace(&mut self.carry, tail);
        String::from_utf8_lossy(&complete)
            .lines()
            .filter(|line| {
                line.contains("** TEST INTERRUPTED **")
                    || line.contains("SchemeActionResultOperation started unexpectedly")
            })
            .map(str::to_string)
            .collect()
    }
}

/// Host-side XCTest supervisor.
///
/// Tails the runner log at `.smix/runner/runner-<UDID>.log` and looks
/// for interrupt patterns (`** TEST INTERRUPTED **`,
/// `SchemeActionResultOperation started unexpectedly`). On match:
/// invokes [`cycle`] to tear the runner down and bring it back up on
/// the same device/port/bundle. Session persistence preserves the
/// client's `Session-Id` across the cycle.
///
/// Backoff: at most one cycle per 60 s (a spurious hit during boot is
/// common). If 5 cycles fire inside 10 minutes the supervisor exits
/// non-zero so a monitoring layer can escalate.
///
/// Runs foreground; SIGINT / SIGTERM to the supervisor cleanly shuts
/// it down. `smix runner down` invoked separately still tears the
/// runner itself down.
pub fn supervise(
    root: &Path,
    port: u16,
    runner_project: Option<&Path>,
) -> Result<(), SuperviseError> {
    let (st, log_path) = supervise_attach(port)?;
    let port = st.port;

    let mut state = Supervisor {
        position: std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0),
        ..Default::default()
    };
    loop {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if state.probe_due() && state.health_trigger(probe_health(port)) {
            let now = std::time::Instant::now();
            if state.may_cycle(now, &CycleTrigger::Health)? {
                print_cycled_event(&format!("health-unreachable x{HEALTH_FAILURE_LIMIT}"), &[]);
                cycle(root, port, runner_project).map_err(SuperviseError::Cycle)?;
                state.cycled(now);
            }
        }
        for marker in state.markers(&log_path) {
            let now = std::time::Instant::now();
            let hit = CycleTrigger::XcodebuildLog {
                line: marker.clone(),
            };
            if state.may_cycle(now, &hit)? {
                print_cycled_event(&marker, &collect_log_context(&log_path, &marker, 5));
                cycle(root, port, runner_project).map_err(SuperviseError::Cycle)?;
                state.cycled(now);
                break;
            }
        }
    }
}

fn probe_health(port: u16) -> bool {
    use std::io::{Read, Write};
    let addr = format!("127.0.0.1:{port}");
    let timeout = std::time::Duration::from_secs(3);
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(
        &match addr.parse() {
            Ok(a) => a,
            Err(_) => return false,
        },
        timeout,
    ) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    if stream
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buf = [0u8; 64];
    match stream.read(&mut buf) {
        Ok(n) if n > 0 => {
            // Any HTTP response line counts as alive; /health
            // never legitimately errors on a healthy runner.
            buf[..n].starts_with(b"HTTP/1.1 200") || buf[..n].starts_with(b"HTTP/1.0 200")
        }
        _ => false,
    }
}

fn supervise_attach(port: u16) -> Result<(RunnerState, PathBuf), SuperviseError> {
    let leases = machine_leases().map_err(SuperviseError::NoLedgers)?;
    let st = crate::runner_state::find(&leases, crate::runner_state::Lookup::Port(port))
        .map_err(SuperviseError::RunnerUnread)?
        .ok_or(SuperviseError::NotRecorded(port))?;
    let log_path = crate::runner_log::runner_output(&st).map_err(SuperviseError::NoLog)?;
    println!(
        "smix runner supervise: attached\n  udid={} port={} log={}",
        st.udid,
        st.port,
        log_path.display()
    );
    Ok((st, log_path))
}

fn print_cycled_event(line: &str, context: &[String]) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let context_json = context
        .iter()
        .map(|l| format!("{:?}", l))
        .collect::<Vec<_>>()
        .join(",");
    let _ = writeln!(
        out,
        r#"{{"event":"RunnerCycled","reasonMatched":{:?},"context":[{}],"atMs":{}}}"#,
        line.trim(),
        context_json,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );
    let _ = out.flush();
}

#[cfg(test)]
mod c9_supervise {
    use super::*;
    use std::io::Write;
    use std::time::Instant;

    #[test]
    fn partial_lines_survive_polls_and_rotation_discards_the_old_tail() {
        let mut log = tempfile::NamedTempFile::new().unwrap();
        let mut state = Supervisor::default();
        write!(log, "** TEST INTER").unwrap();
        assert!(state.markers(log.path()).is_empty());
        writeln!(log, "RUPTED **").unwrap();
        write!(log, "old incomplete ").unwrap();
        assert_eq!(state.markers(log.path()), ["** TEST INTERRUPTED **"]);
        assert!(state.markers(log.path()).is_empty());
        std::fs::write(log.path(), b"new\n").unwrap();
        assert!(state.markers(log.path()).is_empty());
        assert!(state.carry.is_empty());
        assert_eq!(state.position, 4);
    }

    #[test]
    fn health_requires_three_consecutive_failed_probes() {
        let mut state = Supervisor::default();
        assert!((1..20).all(|_| !state.probe_due()));
        assert!(state.probe_due());
        for healthy in [false, false, true, false, false] {
            assert!(!state.health_trigger(healthy));
        }
        assert!(state.health_trigger(false));
        assert!(!state.health_trigger(false));
    }

    #[test]
    fn both_triggers_share_cooldown_and_five_cycles_inside_the_window_stop_the_supervisor() {
        let mut state = Supervisor::default();
        let start = Instant::now();
        let hit = CycleTrigger::XcodebuildLog {
            line: "** TEST INTERRUPTED **".into(),
        };
        let health = CycleTrigger::Health;
        for n in 0..5 {
            let now = start + COOLDOWN * n;
            assert!(matches!(state.may_cycle(now, &hit), Ok(true)));
            state.carry.extend(b"stale");
            state.position = 5;
            state.cycled(now);
            assert!(state.carry.is_empty());
            assert_eq!(state.position, 0);
            assert!(matches!(state.may_cycle(now, &health), Ok(false)));
        }
        // the storm keeps the trigger that asked for the cycle it refused
        for trigger in [&health, &hit] {
            let storm = state.may_cycle(start + COOLDOWN * 5, trigger).unwrap_err();
            let SuperviseError::Storm { trigger: kept, .. } = &storm else {
                panic!("not a storm: {storm}");
            };
            assert_eq!(kept, trigger);
        }
        let storm = state.may_cycle(start + COOLDOWN * 5, &health).unwrap_err();
        assert!(matches!(storm, SuperviseError::Storm { cycles: 5, .. }));
        assert_eq!(
            storm.to_string(),
            format!(
                "supervise: 5 cycles inside {STORM_WINDOW:?} — bailing so a monitoring layer can escalate"
            )
        );
        assert!(matches!(
            state.may_cycle(start + STORM_WINDOW, &hit),
            Ok(true)
        ));
    }
}
