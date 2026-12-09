//! The diagnostic family: what smix has persisted, and the runner's own snapshot.

use crate::CliError;
use crate::DiagnosticAction;
use crate::act;
use std::path::Path;
use std::path::PathBuf;

pub(crate) async fn cmd_diagnostic(action: DiagnosticAction) -> Result<(), CliError> {
    match action {
        DiagnosticAction::Store { root } => store(root).await?,
        DiagnosticAction::Dump {
            json,
            metro_log,
            metro_log_tail_lines,
            runner_port: port,
        } => dump(json, metro_log, metro_log_tail_lines, port).await?,
    }
    Ok(())
}

async fn store(root: PathBuf) -> Result<(), CliError> {
    let store = smix_store::Store::open(&root)
        .map_err(|e| CliError::Other(format!("open store at {}: {e}", root.display())))?;
    let dumped = store
        .dump_json()
        .map_err(|e| CliError::Other(format!("dump store: {e}")))?;
    if crate::outcome::json() {
        let stores: serde_json::Value = serde_json::from_str(&dumped)
            .map_err(|e| CliError::Other(format!("dump store: {e}")))?;
        crate::outcome::print_read(true, &crate::outcome::fields!({ "stores": stores }));
    }
    println!("{dumped}");
    Ok(())
}

async fn dump(
    json: bool,
    metro_log: Option<PathBuf>,
    metro_log_tail_lines: usize,
    port: Option<u16>,
) -> Result<(), CliError> {
    let port = act::runner_port(port)?;
    let client = smix_runner_client::HttpRunnerClient::new(port);
    let mut resp = match client.diagnostic_dump().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "warning: /diagnostic/dump unreachable ({e}); \
                 showing client-side ring buffer only"
            );
            smix_runner_wire::DiagnosticDumpResponse::default()
        }
    };
    // CLI-side metro log tail. Read at
    // dump time from the file path (not from the runner) so
    // it works even when the runner never saw the log tail
    // and doesn't require the runner to have been booted
    // with a subscriber. See smix-metro-log FileTailSubscriber
    // for the runtime path used by `smix run`'s
    // `expect.signal` / `expect.signals` verbs.
    if let Some(ref path) = metro_log {
        match tail_lines(path, metro_log_tail_lines) {
            Ok(lines) => resp.metro_log_tail = lines,
            Err(e) => {
                eprintln!(
                    "warning: --metro-log {} unreadable ({e}); \
                     metro log tail will be empty in dump",
                    path.display()
                );
            }
        }
    }
    // Overlay CLI-side resetAppData
    // counters onto the wire response before display. The
    // runner never sees resetAppData dispatches (they're
    // host-side simctl-openurl calls), so the wire counters
    // for these fields arrive as 0; we merge from the
    // CLI-persisted store.
    let reset_counters = smix_store::telemetry::reset_app_data_counters_snapshot();
    resp.session_counters.reset_app_data_total = reset_counters.reset_app_data_total;
    resp.session_counters.reset_app_data_timed_out = reset_counters.reset_app_data_timed_out;
    // Overlay per-flow retry attribution from the
    // CLI-persisted store. Runner side never sees flow-level
    // retry (it's CLI-orchestrated), so wire arrives empty and
    // we merge from disk here.
    let recent_flows = smix_store::telemetry::recent_flow_attempts();
    resp.recent_flows = recent_flows
        .into_iter()
        .map(|f| {
            let mut rec = smix_runner_wire::FlowAttemptRecord::default();
            rec.flow_name = f.flow_name;
            rec.attempts = f
                .attempts
                .into_iter()
                .map(|a| {
                    let mut w = smix_runner_wire::FlowAttempt::default();
                    w.attempt_index = a.attempt_index;
                    w.status = a.status;
                    w.error_class = a.error_class;
                    w.ips_generated = a.ips_generated;
                    w.wall_ms = a.wall_ms;
                    w
                })
                .collect();
            rec
        })
        .collect();
    let client_side = smix_store::telemetry::recent_subprocesses();

    if json {
        let payload = crate::outcome::fields!({
            "runner": resp,
            "clientSubprocesses": client_side.iter().map(|r| serde_json::json!({
                "argv": r.argv,
                "exitCode": r.exit_code,
                "wallMs": r.wall_ms,
                "stderrHead": r.stderr_head,
                "timestampMs": r.timestamp.duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64).unwrap_or(0),
            })).collect::<Vec<_>>(),
        });
        crate::outcome::print_read(true, &payload);
        return Ok(());
    }

    print_dump(resp, client_side);
    Ok(())
}

fn print_dump(
    resp: smix_runner_wire::DiagnosticDumpResponse,
    client_side: Vec<smix_store::telemetry::SubprocessRecord>,
) {
    println!("=== runner runtime snapshot ===");
    println!("uptime:         {}ms", resp.uptime_ms);
    println!("sim health:     {}", resp.sim_health);
    if let Some(pid) = resp.supervisor_pid {
        println!("supervisor pid: {pid}");
    } else {
        println!("supervisor pid: (none)");
    }
    println!();
    println!("=== open sessions ({}) ===", resp.sessions.len());
    for s in &resp.sessions {
        println!(
            "  {:<38} {:<40} openedAtMs={} lastActivatedAtMs={}",
            s.session_id, s.bundle_id, s.opened_at_ms, s.last_activated_at_ms
        );
    }
    println!();
    // Surface the always-emitted counter fields so callers
    // can numerically check "did the observability actually
    // reach this workload" without dropping into `--json`.
    let ac = &resp.alive_cache;
    println!("=== app-alive cache counters ===");
    println!(
        "  wired={} markDead={} markAlive={} suppressHit={} suppressMiss={}",
        ac.wired,
        ac.mark_dead_total,
        ac.mark_alive_total,
        ac.suppress_hit_total,
        ac.suppress_miss_total,
    );
    println!(
        "  reprobeAttempted={} reprobeSucceeded={} reprobeInvalidatedEarly={} reprobeExhaustedWindow={}",
        ac.reprobe_attempted_total,
        ac.reprobe_succeeded_total,
        ac.reprobe_invalidated_early,
        ac.reprobe_exhausted_window,
    );
    let sc = &resp.session_counters;
    println!();
    println!("=== session lifecycle counters (cumulative, survive close) ===");
    println!(
        "  opened={} closed={} relaunch={} terminate={} launch={}",
        sc.opened_total,
        sc.closed_total,
        sc.relaunch_app_total,
        sc.terminate_app_total,
        sc.launch_app_total,
    );
    println!(
        "  terminate: viaXCUIApplication={} viaFallback={}  # fallback>0 = cooperative terminate failed → potential .ips writes",
        sc.terminate_app_via_xcuiapplication, sc.terminate_app_via_fallback,
    );
    println!(
        "  launch:    reachedForeground={} timedOutBeforeForeground={}  # timedOut>0 → next call may fire during launch → bug_type 309",
        sc.launch_app_reached_foreground, sc.launch_app_timed_out_before_foreground,
    );
    // resetAppData + interactive fingerprint.
    println!(
        "  resetAppData: total={} timedOut={}  # timedOut>0 → URL scheme fired but reset-complete log-line never arrived",
        sc.reset_app_data_total, sc.reset_app_data_timed_out,
    );
    println!(
        "  interactive: reachedInteractive={} timedOutBeforeInteractive={}  # timedOut>0 → process foreground but a11y tree unusable (splash / dev-launcher / sparse annotation)",
        sc.launch_app_reached_interactive, sc.launch_app_timed_out_before_interactive,
    );
    // Top-level lastInteractiveNamedIds sample.
    if !resp.last_interactive_named_ids.is_empty() {
        println!(
            "  lastInteractiveNamedIds ({}): {}",
            resp.last_interactive_named_ids.len(),
            resp.last_interactive_named_ids.join(", "),
        );
    } else {
        println!(
            "  lastInteractiveNamedIds: []  # no launch has completed with a non-empty sample yet",
        );
    }
    println!();
    // External metro log tail. Only printed
    // when the user passed `--metro-log <path>` to this dump
    // command; the runner doesn't buffer for us.
    if !resp.metro_log_tail.is_empty() {
        println!(
            "=== metro log tail (last {} of file) ===",
            resp.metro_log_tail.len()
        );
        for line in &resp.metro_log_tail {
            println!("  {}", line);
        }
        println!();
    }
    // Retry-attribution roll-up.
    if !resp.recent_flows.is_empty() {
        println!("=== recent flows (retry attribution) ===");
        for flow in &resp.recent_flows {
            println!("  flow: {}", flow.flow_name);
            for attempt in &flow.attempts {
                let err = attempt
                    .error_class
                    .as_deref()
                    .map(|c| format!(" errorClass={c}"))
                    .unwrap_or_default();
                let ips = attempt
                    .ips_generated
                    .as_deref()
                    .map(|p| format!(" ipsGenerated={p}"))
                    .unwrap_or_default();
                println!(
                    "    attempt #{} status={} wallMs={}{}{}",
                    attempt.attempt_index, attempt.status, attempt.wall_ms, err, ips,
                );
            }
        }
        println!();
    }
    println!(
        "=== runner-side subprocesses (last {} of {}) ===",
        resp.recent_subprocesses.len().min(20),
        resp.recent_subprocesses.len(),
    );
    for r in resp.recent_subprocesses.iter().rev().take(20) {
        let code = r
            .exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "-".into());
        let head = if r.stderr_head.is_empty() {
            String::new()
        } else {
            format!(" err={:?}", r.stderr_head)
        };
        println!(
            "  {:>13}ms  code={:>3}  {}{}",
            r.wall_ms,
            code,
            r.argv.join(" "),
            head
        );
    }
    println!();
    println!(
        "=== client-side subprocesses (last {} of {}) ===",
        client_side.len().min(20),
        client_side.len(),
    );
    for r in client_side.iter().rev().take(20) {
        let code = r
            .exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "-".into());
        let head = if r.stderr_head.is_empty() {
            String::new()
        } else {
            format!(" err={:?}", r.stderr_head)
        };
        println!(
            "  {:>13}ms  code={:>3}  simctl {}{}",
            r.wall_ms,
            code,
            r.argv.join(" "),
            head
        );
    }
}

/// Read the last `n` lines from `path`. Seeks
/// from EOF backward in 8 KB chunks, splitting on `\n`, until it has
/// gathered `n` lines or reached BOF. Handles the "file smaller than
/// one chunk" and "file has no trailing newline" cases. Returns
/// oldest → newest ordered lines with newlines stripped.
///
/// Not tokio — this is called from a sync context (dump command is
/// sync-shaped inside an async fn) and the operation is one-shot at
/// dump time. For streaming tail during a run, use
/// `smix_metro_log::subscriber::FileTailSubscriber` which handles the
/// growing-file case.
pub(crate) fn tail_lines(path: &Path, n: usize) -> std::io::Result<Vec<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let end = f.seek(SeekFrom::End(0))?;
    if end == 0 || n == 0 {
        return Ok(Vec::new());
    }
    let chunk_size: u64 = 8192;
    let mut pos = end;
    let mut buf: Vec<u8> = Vec::new();
    let mut line_count = 0usize;
    // Read backward until we have n+1 newlines (so we can drop the
    // partial line at the start) or we hit BOF.
    while pos > 0 && line_count <= n {
        let read_from = pos.saturating_sub(chunk_size);
        let read_len = (pos - read_from) as usize;
        pos = read_from;
        f.seek(SeekFrom::Start(read_from))?;
        let mut chunk = vec![0u8; read_len];
        f.read_exact(&mut chunk)?;
        chunk.append(&mut buf);
        buf = chunk;
        line_count = buf.iter().filter(|&&b| b == b'\n').count();
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if lines.len() > n {
        lines = lines.split_off(lines.len() - n);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    // tail_lines behavior lock-ins. Small chunk
    // reads deliberately (not just 1 huge chunk) so the "read
    // backward in 8 KB chunks" logic is exercised for files smaller,
    // equal, and larger than one chunk.

    #[test]
    fn tail_lines_returns_last_n_when_file_larger_than_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.log");
        let content = (0..5000)
            .map(|i| format!("line-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&path, format!("{content}\n")).unwrap();
        let tail = tail_lines(&path, 3).unwrap();
        assert_eq!(tail, vec!["line-4997", "line-4998", "line-4999"]);
    }

    #[test]
    fn tail_lines_returns_all_when_file_smaller_than_n() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.log");
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let tail = tail_lines(&path, 10).unwrap();
        assert_eq!(tail, vec!["one", "two", "three"]);
    }

    #[test]
    fn tail_lines_handles_no_trailing_newline() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("noeol.log");
        std::fs::write(&path, "alpha\nbeta").unwrap();
        let tail = tail_lines(&path, 5).unwrap();
        assert_eq!(tail, vec!["alpha", "beta"]);
    }

    #[test]
    fn tail_lines_returns_empty_for_zero_n() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("any.log");
        std::fs::write(&path, "content\n").unwrap();
        assert!(tail_lines(&path, 0).unwrap().is_empty());
    }

    #[test]
    fn tail_lines_returns_empty_for_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.log");
        std::fs::write(&path, b"").unwrap();
        assert!(tail_lines(&path, 100).unwrap().is_empty());
    }

    #[test]
    fn tail_lines_survives_utf8_split_across_chunk_boundary() {
        // Craft a file where a multibyte utf-8 sequence straddles our
        // 8192-byte chunk boundary. Uses "😀" (4 bytes) placed at
        // offsets that land on the boundary. String::from_utf8_lossy
        // must produce a valid string even if one chunk has partial
        // bytes.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("utf8.log");
        // 8189 bytes of ASCII + one 😀 (4 bytes) so the 😀 starts at
        // offset 8189 = the first chunk read covers bytes 0..8192,
        // which cuts the emoji in half.
        let prefix = "a".repeat(8189);
        let content = format!("{prefix}😀\ntail-line\n");
        std::fs::write(&path, content).unwrap();
        let tail = tail_lines(&path, 1).unwrap();
        assert_eq!(tail, vec!["tail-line"]);
    }
}
