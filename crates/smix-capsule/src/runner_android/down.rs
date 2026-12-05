use super::*;

/// Is this package present on the device?
///
/// `pm list packages <name>` prefix-matches, so the answer is checked
/// against the exact line rather than "did anything come back".
fn package_installed(serial: &str, package: &str) -> Result<bool, String> {
    installed_from(
        adb(serial)
            .args(["shell", "pm", "list", "packages", package])
            .output(),
        package,
    )
}

/// [`package_installed`], given the answer to `pm list packages`.
pub(crate) fn installed_from(
    out: std::io::Result<std::process::Output>,
    package: &str,
) -> Result<bool, String> {
    let out = out.map_err(|e| format!("could not run `pm list packages {package}`: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "`pm list packages {package}` exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|l| l.trim() == format!("package:{package}")))
}

/// Remove the instrumentation package this runner installs.
///
/// `up` installs a package onto the device and `down` only stops it —
/// which left smix able to put something on a phone and unable to take
/// it off. On an emulator that is untidy; on somebody's own device it is
/// smix leaving its things in a house it was let into.
///
/// Stops the instrumentation first: uninstalling a package whose process
/// is running is a harder ask, and the stop is idempotent.
pub fn uninstall(serial: &str) -> Result<(), String> {
    smix_adb::adb_usable()?;
    forwards::force_stop(serial)?;
    let receipt = forwards::remove_our_forwards(serial);
    if let Some(why) = receipt.unread {
        return Err(format!(
            "the forwards on {serial} could not be listed: {why}"
        ));
    }
    if !receipt.failed.is_empty() {
        let left: Vec<String> = receipt
            .failed
            .iter()
            .map(|(p, why)| format!("host port {p}: {why}"))
            .collect();
        return Err(format!(
            "forwards onto the runner on {serial} were left open: {}",
            left.join("; ")
        ));
    }
    // Ask whether it is there before removing it.
    //
    // The tempting shortcut is to run the removal and treat its error as
    // "already gone" — but Android answers a missing package with
    // `DELETE_FAILED_INTERNAL_ERROR`, the same code a device policy that
    // genuinely refuses the removal returns. Reading idempotence out of
    // that string would swallow the real failure. Asking first keeps the
    // two apart: absent is reported as absent, and a refusal stays a
    // refusal.
    if !package_installed(serial, TEST_PACKAGE)? {
        println!("runner uninstall: {TEST_PACKAGE} is not installed on {serial}");
        return Ok(());
    }
    let out = adb(serial)
        .args(["uninstall", TEST_PACKAGE])
        .output()
        .map_err(|e| format!("uninstall {TEST_PACKAGE}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() && !stdout.contains("Failure") {
        println!("runner uninstall: {TEST_PACKAGE} removed from {serial}");
        return Ok(());
    }
    Err(format!(
        "adb uninstall {TEST_PACKAGE} failed on {serial}: {}",
        if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        }
    ))
}

/// Stop the instrumentation, drop the port forward, and clear the rows.
pub fn down(serial: &str) -> Result<(), DownError> {
    down_with(serial, false)
}

/// [`down`], and with `take_over` also end a runner a live process other
/// than this one is holding. The consent lives in the flag: only a
/// person who can see whose run it is can decide it should end.
///
/// An Android device has exactly one runner (one instrumentation
/// package, one fixed device-side port), so `down` is not scoped by port:
/// on 2026-08-29 `runner down --device emulator-5554` closed a consumer's
/// port 28080 along with ours. The holder is read before anything is
/// stopped, and a holder that cannot be read stops it too.
pub fn down_with(serial: &str, take_over: bool) -> Result<(), DownError> {
    smix_adb::adb_usable()?;
    let leases = crate::runner::machine_leases().map_err(DownError::Refused)?;
    crate::holder_gate::android_gate(&leases, serial, take_over, "down")?;
    // `am force-stop` on the instrumentation package is what actually
    // ends the server; killing the host-side adb client would leave the
    // on-device process running and the port still answering.
    let stopped = forwards::force_stop(serial);
    let receipt = forwards::remove_our_forwards(serial);
    let verdict = down_verdict(serial, stopped, &receipt);
    if let Err(e) = settle_android_rows(&leases, serial, &verdict) {
        eprintln!("runner down: lease ledger not updated: {e}");
    }
    println!("{}", verdict?);
    Ok(())
}

/// Is the runner answering on this port built from a different smix?
///
/// `None` is "too old to say", not "different". A runner that predates
/// the `runnerVersion` field answers the legacy body, and reading that
/// as a mismatch would reinstall on every `up` against it -- turning a
/// runner this cannot judge into one it keeps replacing.
///
/// Named and separate so it can be put in front of both answers without
/// a device: the way to see this decide wrong on a real one is to let it
/// drive somebody else's runner, which is the thing it exists to stop.
pub fn runner_is_not_ours(running: Option<&str>, ours: &str) -> bool {
    running.is_some_and(|v| v != ours)
}
