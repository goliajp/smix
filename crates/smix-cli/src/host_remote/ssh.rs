//! The other end of `--host`: the shell line run there, the device watch
//! beside a boot, and the ssh and rsync calls that carry it.

use std::process::Command;

use super::version::version_check;

/// The shell line run over there: the settings, the version check, and the
/// command, under `bench-lock heavy` where the machine has it, filed there
/// under `key`. The command
/// runs in the background with this ssh's input, so its process id can be
/// said first ([`PID_LINE`]) for [`end_remote`](super::after::end_remote) to stop it by.
pub(super) fn remote_script(
    args: &[String],
    env: &[(String, String)],
    (key, until): (&str, &str),
    prelude: &str,
    locked: bool,
    before: Option<&str>,
) -> String {
    let exports: String = env
        .iter()
        .map(|(k, v)| format!("export {k}={}; ", quote(v)))
        .collect();
    let line: Vec<String> = args.iter().skip(1).map(|a| quote(a)).collect();
    let check = version_check(env!("CARGO_PKG_VERSION"));
    format!(
        "cd \"$HOME\" && {exports}S=\"${{SMIX_HOST_SMIX:-smix}}\"; \
         export SMIX_WORKSPACE=\"$HOME/{WORKSPACE}\"; mkdir -p \"$SMIX_WORKSPACE/.smix\"; \
         {check}{prelude}exec 3<&0; \
         if [ {locked} = 1 ] && [ -x /usr/local/bin/bench-lock ]; then \
         /usr/local/bin/bench-lock heavy --key {key} --until {until} \"$S\" {cmd} <&3 & \
         else \"$S\" {cmd} <&3 & fi; \
         c=$!; echo \"{PID_LINE}$c\" >&2; {before}wait \"$c\"",
        key = quote(key),
        until = until,
        prelude = prelude,
        cmd = line.join(" "),
        locked = u8::from(locked),
        before = before.unwrap_or(""),
    )
}

/// A `bench-lock hold` declared for as long as a booted device stays up,
/// started beside its `sim boot`: it locks nothing and holds nobody up, and
/// says on that machine whose running simulator this is (its UDID in the
/// declaration), for whoever looks after the machine's simulators. A
/// `heavy` kept for a device's whole life held a queued benchmark, and
/// every job behind it, for as long. The watch looks every 5 s for the
/// device to come up (while the boot runs, for its own wait and 15 minutes
/// more at most), then
/// declares the hold and looks every 30 s until the device is no longer
/// listed as running, whoever shut it down. Detached from this ssh session
/// on purpose; on a machine without `bench-lock` it is not started, and a
/// device that already has one gets no second.
pub(super) fn keep_while_up(device: &str, wait_secs: u64, key: &str) -> String {
    let up = "${SMIX_HOST_SMIX:-smix} sim list 2>/dev/null | awk -v id=\"$1\" '$1 == id && / (Booted|device) / {f=1} END {exit !f}'";
    let watch = format!(
        "dev=\"$0\"; boot=\"$1\"; mark=\"smix keeps $dev up\"; left={limit}; \
         up() {{ {up}; }}; \
         while [ \"$left\" -gt 0 ]; do \
           id=$(${{SMIX_HOST_SMIX:-smix}} sim resolve --device \"$dev\" 2>/dev/null | tail -1); \
           [ -n \"$id\" ] && up \"$id\" && break; \
           kill -0 \"$boot\" 2>/dev/null || break; \
           sleep 5; left=$((left - 5)); \
         done; \
         [ -n \"$id\" ] && up \"$id\" || exit 0; \
         /usr/local/bin/bench-lock status 2>/dev/null | grep -qF \"$mark\" && exit 0; \
         exec /usr/local/bin/bench-lock hold --key {key} --until \"$mark ($id)\" sh -c {loop} keeper \"$id\"",
        key = quote(key),
        limit = wait_secs + 900,
        loop = quote(&format!("while {up}; do sleep 30; done")),
    );
    format!(
        "if [ -x /usr/local/bin/bench-lock ]; then \
         nohup sh -c {watch} {dev} \"$c\" </dev/null >/dev/null 2>&1 & \
         fi; ",
        watch = quote(&watch),
        dev = quote(device),
    )
}

/// A boot over there in two steps: the wait for room first, holding no
/// lock (a waiting holder keeps a queued benchmark, and everything behind
/// it, waiting too), then the boot itself under `bench-lock heavy`, so a
/// benchmark measuring or queued there holds the boot back rather than the
/// boot landing in its measurement. The lock's note names the device's
/// UDID or serial and who asked (`SMIX_LEASE_HOLDER`, else `SMIX_OWNER`).
/// Returns the shell run before the command and the lock's note.
pub(super) fn boot_steps(device: &str, wait_ms: u64) -> (String, String) {
    let dev = quote(device);
    let prelude = format!(
        "export SMIX_BOOT_LOCKED=1; u=$(\"$S\" sim resolve --device {dev} 2>/dev/null | tail -1); \
         \"$S\" sim budget --device {dev} --wait-ms {wait_ms} >&2 || exit $?; "
    );
    let until = format!(
        "\"smix boots {} (${{u:-starting}}) for ${{SMIX_LEASE_HOLDER:-${{SMIX_OWNER:-someone}}}}\"",
        device.replace(['"', '$', '`', '\\'], "")
    );
    (prelude, until)
}

/// Where commands sent with `--host` keep the runner state a workspace
/// holds (`.smix/`), under the other machine's home: one place, kept from
/// one command to the next, as `runner up`, `tap` and `runner down` share it.
pub(super) const WORKSPACE: &str = ".local/share/smix/host-workspace";

/// The line the remote script says its command's process id on, first,
/// on standard error; kept from the caller.
pub(super) const PID_LINE: &str = "smix-host-pid ";

/// `s` as one word for a POSIX shell.
pub(super) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r#"'"'"'"#))
}

pub(super) fn parent_of(remote: &str) -> &str {
    remote.rsplit_once('/').map_or(remote, |(d, _)| d)
}

pub(super) fn ssh(host: &str) -> Command {
    let mut c = Command::new("ssh");
    c.args(["-o", "BatchMode=yes", host]);
    c
}

pub(super) fn rsync(from: &str, to: &str) -> Result<(), String> {
    let out = Command::new("rsync")
        .args(["-a", from, to])
        .output()
        .map_err(|e| format!("could not start rsync: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_boot_s_own_wait_is_left_out_under_the_lock() {
        let argv: Vec<String> = [
            "smix",
            "sim",
            "boot",
            "--device",
            "x",
            "--wait-ms",
            "600000",
            "--cold",
            "--wait-ms=5",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            crate::boot_lock::without_wait(argv),
            ["smix", "sim", "boot", "--device", "x", "--cold"]
        );
        let (prelude, until) = boot_steps("qip-insight-01", 600_000);
        assert!(
            prelude.contains("sim budget --device 'qip-insight-01' --wait-ms 600000"),
            "{prelude}"
        );
        assert!(
            until.contains("smix boots qip-insight-01 (${u:-starting})"),
            "{until}"
        );
    }

    #[test]
    fn a_word_is_quoted_whole() {
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), r#"'it'"'"'s'"#);
        assert_eq!(quote(""), "''");
    }
}
