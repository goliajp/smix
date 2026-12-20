use super::*;

/// ssh's own exit code for a transport failure (connection refused,
/// auth denied, host unreachable). Disjoint from smix's exit space
/// {0,1,2,3,4,5,6,130,143}, and the max of both, so the worst-of-nodes
/// aggregate is fail-safe: transport loss always wins.
pub const SSH_TRANSPORT_EXIT: u8 = 255;

#[must_use]
pub fn is_transport_failure(code: u8) -> bool {
    code == SSH_TRANSPORT_EXIT
}

/// POSIX single-quote escaping. Always quotes — bare-safe input too —
/// so the remote command has one deterministic shape.
#[must_use]
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The tokens a node's slot passes to its remote smix: the caller's
/// (already shell-quoted), then `--runner-port` when the roster names one.
///
/// One place, so the ignored e2e tests drive a node on the port its roster
/// says, as `smix run --nodes` does — not on one handed to them separately.
pub fn slot_passthrough(node: &NodeSpec, passthrough: &[String]) -> Vec<String> {
    let mut out = passthrough.to_vec();
    if let Some(port) = node.runner_port {
        out.push(shell_quote("--runner-port"));
        out.push(shell_quote(&port.to_string()));
    }
    out
}

/// Build the argv for `ssh` (the `"ssh"` word itself excluded, the same
/// convention as `child_argv` excluding the exe — spawning is C3's leg):
/// batch-mode options, the node's host, and one remote command string.
///
/// The remote command is `parallel::child_argv` verbatim — the smix-side
/// argv is composed in one place, federation only wraps the SSH skin —
/// with the data tokens (flows, device ref) shell-quoted, prefixed by a
/// `cd` into the node's repo, and `--json` appended
/// unconditionally: the merge loop reads the remote stdout as JSON
/// lines, and the single-machine passthrough never carries `--format`.
/// The device ref is forwarded verbatim, and its platform as
/// `--platform` right after it: the node's smix does not guess one.
#[cfg(test)]
#[must_use]
pub fn remote_argv(
    node: &NodeSpec,
    flows: &[String],
    device: &NodeDevice,
    passthrough: &[String],
) -> Vec<String> {
    remote_argv_as(
        node,
        flows,
        device,
        (passthrough, &crate::values_ahead::Sent::default()),
        RemoteFormat::Json,
    )
}

/// What a node's smix is asked to print on stdout for its flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteFormat {
    /// One object a flow, each on its line.
    Json,
    /// One JUnit XML document.
    Junit,
}

/// The argv a node's smix runs for its flows, with the format flag
/// `format` names in place of `--json`. The variables `sent` names are read
/// off ssh's standard input first, where [`Sent::bytes`] puts their values.
///
/// [`Sent::bytes`]: crate::values_ahead::Sent::bytes
#[must_use]
pub fn remote_argv_as(
    node: &NodeSpec,
    flows: &[String],
    device: &NodeDevice,
    (passthrough, sent): (&[String], &crate::values_ahead::Sent),
    format: RemoteFormat,
) -> Vec<String> {
    let flag = match format {
        RemoteFormat::Json => "--json",
        RemoteFormat::Junit => "--junit",
    };
    let quoted_flows: Vec<String> = flows.iter().map(|f| shell_quote(f)).collect();
    let mut with_platform = vec![
        shell_quote("--platform"),
        shell_quote(device.platform.as_str()),
    ];
    with_platform.extend(passthrough.iter().cloned());
    let smix_argv = crate::parallel::child_argv(
        &quoted_flows,
        &shell_quote(&device.device_ref),
        &with_platform,
    );
    let remote = format!(
        "{}cd {} && target/release/smix {} {flag}",
        sent.reader("smix run --nodes"),
        shell_quote(&node.repo),
        smix_argv.join(" ")
    );
    vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        node.host.clone(),
        remote,
    ]
}

/// The freshness stamp, touched after a successful `cargo build` on the
/// node. `target/` is excluded from the source rsync, so a sync can
/// never forge freshness — only a real rebuild lays the stamp.
pub const FED_BUILD_STAMP: &str = "target/.smix-fed-stamp";

/// One flow's report line from a remote `--json` stdout. `raw`
/// keeps the whole line as parsed — the C4 merge layer consumes it;
/// C3 does not reshape it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowReport {
    pub flow: String,
    pub outcome: String,
    pub raw: serde_json::Value,
}

#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    #[error("remote stdout line is not JSON (protocol violation): {line}")]
    NotJson { line: String },
    #[error("remote report line is missing '{field}': {line}")]
    MissingField { field: &'static str, line: String },
    #[error("remote JUnit document has a <testsuite> that does not end (protocol violation)")]
    UnclosedSuite,
}

/// Parse a remote `--json` stdout into per-flow reports. The
/// remote stdout is a trust boundary: under `--json` it must
/// carry only JSON lines (noise is stderr's — verified on the wire),
/// so any non-JSON line is a protocol violation surfaced as an error,
/// never skipped. Blank lines between reports are not violations.
pub fn parse_report_lines(stdout: &str) -> Result<Vec<FlowReport>, ReportError> {
    let mut reports = Vec::new();
    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let raw: serde_json::Value =
            serde_json::from_str(line).map_err(|_| ReportError::NotJson {
                line: line.to_string(),
            })?;
        let field = |name: &'static str| -> Result<String, ReportError> {
            raw.get(name)
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .ok_or(ReportError::MissingField {
                    field: name,
                    line: line.to_string(),
                })
        };
        let flow = field("flow")?;
        let outcome = field("runOutcome")?;
        reports.push(FlowReport { flow, outcome, raw });
    }
    Ok(reports)
}

/// Build the argv for the readiness gate — a read-only probe (repair,
/// i.e. rebuilding, is the sync script's job, never the gate's). Same
/// ssh conventions as `remote_argv`: no `"ssh"` word, batch mode, one
/// quoted remote command. The order is fail-safe: a missing stamp
/// fails `test -f` before anything else, so "never rebuilt" reads as
/// stale, not fresh.
#[must_use]
pub fn readiness_argv(node: &NodeSpec) -> Vec<String> {
    let remote = format!(
        "cd {} && test -f {FED_BUILD_STAMP} && test -x target/release/smix && \
         [ -z \"$(find crates -name '*.rs' -newer {FED_BUILD_STAMP})\" ]",
        shell_quote(&node.repo),
    );
    vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        node.host.clone(),
        remote,
    ]
}

/// A remote command's full result: exit code plus both streams,
/// captured whole. SSH keeps the remote stdout/stderr split intact
/// on the wire, and federation depends on that — stdout is the JSON
/// report channel, stderr the noise channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteOutput {
    pub exit: u8,
    pub stdout: String,
    pub stderr: String,
}

/// Spawn `ssh` with the given argv and capture everything. No retry,
/// no timeout here — ssh's own transport failures surface as the 255
/// sentinel and win the worst-of-nodes aggregate; wrapping them would
/// hide exactly the signal the merge loop needs. A signal-killed ssh
/// has no exit code and maps to 1, the same shape `run_parallel` uses.
pub fn run_ssh(argv: &[String]) -> std::io::Result<RemoteOutput> {
    capture(std::process::Command::new("ssh").args(argv))
}

fn capture(cmd: &mut std::process::Command) -> std::io::Result<RemoteOutput> {
    let out = cmd.output()?;
    Ok(RemoteOutput {
        exit: out.status.code().map_or(1, |c| c.clamp(0, 255) as u8),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Where a federation run's `--debug-output` artifacts land on each
/// node, relative to the node's repo (bare-safe: it rides the remote
/// argv passthrough verbatim, unquoted).
pub const FED_ARTIFACT_DIR: &str = ".smix/fed-artifacts";

/// Build the argv for the artifact-recovery `rsync` (the `"rsync"` word
/// itself excluded, the same convention as `readiness_argv`): archive
/// pull of the node's remote artifact dir into a per-node local subdir.
/// Trailing slashes on both sides give directory-content semantics; the
/// local side is keyed by the node name, so same-basename artifacts
/// from different nodes never collide — the wrapper layer solves the
/// collision, the bundle content stays untouched.
#[must_use]
pub fn artifact_pull_argv(node: &NodeSpec, remote_dir: &str, local_dir: &str) -> Vec<String> {
    vec![
        "-a".to_string(),
        format!(
            "{}:{}",
            node.host,
            shell_quote(&format!("{}/{}/", node.repo, remote_dir))
        ),
        format!("{}/{}/", local_dir, node.name),
    ]
}

/// Spawn `rsync` with the given argv and capture everything — the same
/// shape as `run_ssh`: no retry, no timeout, a transfer failure
/// surfaces as its own non-zero exit.
///
/// The remote path in the argv is already quoted for the remote shell.
/// rsync 3.2.4 and later escape remote arguments themselves unless
/// `RSYNC_OLD_ARGS` is set, which turns those quotes into literal
/// characters of the path; openrsync ignores the variable and always
/// hands the path to the remote shell.
pub fn run_rsync(argv: &[String]) -> std::io::Result<RemoteOutput> {
    capture(
        std::process::Command::new("rsync")
            .args(argv)
            .env("RSYNC_OLD_ARGS", "1"),
    )
}
