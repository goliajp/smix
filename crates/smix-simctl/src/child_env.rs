use super::*;

// -------------------- raw spawn primitive --------------------------------

/// Preserve complete characters in the diagnostic ring's 256-byte stderr prefix.
pub(crate) fn stderr_head(stderr: &str) -> String {
    stderr[..stderr.floor_char_boundary(256)].to_owned()
}

/// Execute `xcrun simctl <args>` and capture stdout/stderr.
pub(crate) async fn simctl_capture(args: &[&str]) -> Result<(Vec<u8>, String), DeviceControlError> {
    simctl_capture_env(args, &[]).await
}

/// `simctl_capture` with extra envp pairs set on the spawned process.
/// The `xcrun simctl launch` subcommand uses this to inject
/// `SIMCTL_CHILD_<KEY>=<VAL>` vars that the launched app sees as
/// `ProcessInfo().environment["KEY"]`. `env` entries here are passed
/// verbatim — caller composes the `SIMCTL_CHILD_` prefix via
/// [`compose_child_env`].
pub(crate) async fn simctl_capture_env(
    args: &[&str],
    env: &[(String, String)],
) -> Result<(Vec<u8>, String), DeviceControlError> {
    let mut cmd = Command::new("xcrun");
    cmd.arg("simctl").stdin(std::process::Stdio::null());
    for a in args {
        cmd.arg(a);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    let started = std::time::Instant::now();
    let span = smix_timing::span_with(|| format!("spawn xcrun simctl {}", args.join(" ")));
    let output = cmd.output().await?;
    drop(span);
    let wall_ms = started.elapsed().as_millis() as u64;
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    // Every simctl invocation records to the ring buffer regardless of
    // exit status.
    smix_store::telemetry::record_subprocess(SubprocessRecord {
        argv: std::iter::once("xcrun".to_string())
            .chain(std::iter::once("simctl".to_string()))
            .chain(args.iter().map(|s| s.to_string()))
            .collect(),
        exit_code: output.status.code(),
        wall_ms,
        stderr_head: stderr_head(&stderr),
        timestamp: std::time::SystemTime::now(),
    });
    if !output.status.success() {
        return Err(DeviceControlError::NonZeroExit {
            subcommand: args.first().map(|s| s.to_string()).unwrap_or_default(),
            argv: std::iter::once("xcrun".to_string())
                .chain(std::iter::once("simctl".to_string()))
                .chain(args.iter().map(|s| s.to_string()))
                .collect(),
            code: output.status.code().unwrap_or(-1),
            stderr,
            wall_ms,
        });
    }
    Ok((output.stdout, stderr))
}

pub(crate) async fn simctl_run(args: &[&str]) -> Result<String, DeviceControlError> {
    let (stdout, _) = simctl_capture(args).await?;
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// Like [`simctl_run`] but injects `child_env` envp on the spawned
/// process. Used by the env-aware launch path so the launched app can
/// read deploy-time secrets / endpoints via `ProcessInfo`.
pub(crate) async fn simctl_run_env(
    args: &[&str],
    env: &[(String, String)],
) -> Result<String, DeviceControlError> {
    let (stdout, _) = simctl_capture_env(args, env).await?;
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// Compose user-provided `(key, value)` pairs into the `SIMCTL_CHILD_*`
/// envp that `xcrun simctl launch` strips and delivers to the launched
/// app. Idempotent: a key that already starts with `SIMCTL_CHILD_` is
/// passed through unchanged.
///
/// # Example
///
/// ```
/// use smix_simctl::compose_child_env;
/// let composed = compose_child_env(&[("SMIX_PERF_RECEIVER_URL", "http://h:9999")]);
/// assert_eq!(
///     composed,
///     vec![(
///         "SIMCTL_CHILD_SMIX_PERF_RECEIVER_URL".to_string(),
///         "http://h:9999".to_string(),
///     )]
/// );
/// ```
pub fn compose_child_env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| {
            let key = if k.starts_with("SIMCTL_CHILD_") {
                (*k).to_string()
            } else {
                format!("SIMCTL_CHILD_{k}")
            };
            (key, (*v).to_string())
        })
        .collect()
}
