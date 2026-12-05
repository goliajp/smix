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
pub fn supervise(root: &Path, port: u16, runner_project: Option<&Path>) -> Result<(), String> {
    let st =
        crate::runner_state::find(&machine_leases()?, crate::runner_state::Lookup::Port(port))?
            .ok_or_else(|| {
                format!(
                    "no runner recorded on port {port} — supervise attaches to a known runner; \
             run `smix runner up <device> --bundle <id>` first"
                )
            })?;
    let log_path = crate::runner_log::runner_output(&st)?;
    let port = st.port;
    println!(
        "smix runner supervise: attached\n  udid={} port={} log={}",
        st.udid,
        st.port,
        log_path.display()
    );

    let mut position: u64 = std::fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
    let mut last_cycle_at: Option<std::time::Instant> = None;
    let mut cycle_times: Vec<std::time::Instant> = Vec::new();
    let interrupt_patterns: &[&str] = &[
        "** TEST INTERRUPTED **",
        "SchemeActionResultOperation started unexpectedly",
    ];
    let cycle_cooldown = std::time::Duration::from_secs(60);
    let storm_window = std::time::Duration::from_secs(600);
    let storm_threshold = 5;

    // Health-unreachable trigger. The log-marker triggers only fire
    // when xcodebuild prints a recognizable death banner, but a runner
    // can die with NO marker at all (e.g. warm derived-data reuse after
    // a downgrade sync), which the supervisor would otherwise sit
    // through. Probe GET /health every ~10 s; 3 consecutive failures
    // (~30 s unreachable) is a cycle trigger through the same cooldown +
    // storm accounting as the log markers.
    let health_probe_every = 20; // × 500 ms sleep = ~10 s cadence
    let health_fail_threshold = 3;
    let mut loop_ticks: u64 = 0;
    let mut health_consecutive_fails: u32 = 0;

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

    let mut carry = String::new();
    loop {
        // Sleep between polls; keeps CPU low.
        std::thread::sleep(std::time::Duration::from_millis(500));

        // Periodic health probe (see above).
        loop_ticks += 1;
        if loop_ticks.is_multiple_of(health_probe_every) {
            if probe_health(port) {
                health_consecutive_fails = 0;
            } else {
                health_consecutive_fails += 1;
                eprintln!(
                    "supervise: /health unreachable ({health_consecutive_fails}/{health_fail_threshold})"
                );
                if health_consecutive_fails >= health_fail_threshold {
                    health_consecutive_fails = 0;
                    let now = std::time::Instant::now();
                    let in_cooldown = last_cycle_at
                        .map(|prev| now.duration_since(prev) < cycle_cooldown)
                        .unwrap_or(false);
                    if in_cooldown {
                        eprintln!(
                            "supervise: health trigger within {:?} of last cycle — skipping (cooldown)",
                            cycle_cooldown
                        );
                    } else {
                        cycle_times.retain(|t| now.duration_since(*t) < storm_window);
                        if cycle_times.len() >= storm_threshold {
                            return Err(format!(
                                "supervise: {} cycles inside {:?} — bailing so a monitoring \
                                 layer can escalate",
                                cycle_times.len(),
                                storm_window
                            ));
                        }
                        use std::io::Write;
                        let mut out = std::io::stdout().lock();
                        let _ = writeln!(
                            out,
                            r#"{{"event":"RunnerCycled","reasonMatched":"health-unreachable x{}","context":[],"atMs":{}}}"#,
                            health_fail_threshold,
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0)
                        );
                        let _ = out.flush();
                        match cycle(root, port, runner_project) {
                            Ok(()) => {
                                cycle_times.push(now);
                                last_cycle_at = Some(now);
                                position = 0;
                                carry.clear();
                            }
                            Err(e) => {
                                return Err(format!("supervise: cycle failed: {e}"));
                            }
                        }
                    }
                }
            }
        }

        let meta = match std::fs::metadata(&log_path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let current_len = meta.len();
        if current_len < position {
            // Log rotated — reset to start of file.
            position = 0;
            carry.clear();
        }
        if current_len == position {
            continue;
        }
        // Read new bytes.
        use std::io::{Read, Seek, SeekFrom};
        let mut f = match std::fs::File::open(&log_path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if f.seek(SeekFrom::Start(position)).is_err() {
            continue;
        }
        let mut buf = String::new();
        if f.read_to_string(&mut buf).is_err() {
            // Non-UTF8 chunk — skip and advance.
            position = current_len;
            continue;
        }
        position = current_len;
        carry.push_str(&buf);
        // Match line-by-line so an interrupt marker split across chunks
        // still fires correctly on the reassembled line.
        let mut lines: Vec<&str> = carry.lines().collect();
        // If the last line doesn't end with \n the current position may
        // land mid-line — keep it as carry for the next iter.
        let keep_last = !carry.ends_with('\n');
        let tail = if keep_last {
            lines.pop().unwrap_or("").to_string()
        } else {
            String::new()
        };
        for line in &lines {
            let matched = interrupt_patterns.iter().any(|p| line.contains(p));
            if !matched {
                continue;
            }
            let now = std::time::Instant::now();
            if last_cycle_at.is_some_and(|prev| now.duration_since(prev) < cycle_cooldown) {
                eprintln!(
                    "supervise: interrupt hit within {:?} of last cycle — \
                     skipping (cooldown)",
                    cycle_cooldown
                );
                continue;
            }
            // Storm check: prune expired timestamps, then check count.
            cycle_times.retain(|t| now.duration_since(*t) < storm_window);
            if cycle_times.len() >= storm_threshold {
                return Err(format!(
                    "supervise: {} cycles inside {:?} — bailing so a monitoring \
                     layer can escalate",
                    cycle_times.len(),
                    storm_window
                ));
            }
            // Flush after every JSON event so anything parsing
            // supervisor stdout sees the event immediately even when
            // the outer flow crashes fast right after.
            //
            // Attach the surrounding ±5 lines of runner log context so
            // the cycle can be classified without a separate grep.
            // Context is best-effort — if the log file has been rotated
            // between the trigger and the read we still emit the event
            // with an empty context.
            let context: Vec<String> = collect_log_context(&log_path, line, 5);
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
            match cycle(root, port, runner_project) {
                Ok(()) => {
                    cycle_times.push(now);
                    last_cycle_at = Some(now);
                    // After cycle succeeds the log path is truncated
                    // (up recreates the file). Reset our position.
                    position = 0;
                    carry.clear();
                    break;
                }
                Err(e) => {
                    return Err(format!("supervise: cycle failed: {e}"));
                }
            }
        }
        carry = tail;
    }
}
