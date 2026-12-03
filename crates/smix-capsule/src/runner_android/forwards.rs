//! What an Android `runner down` closed, and the sentence it says about it.
//!
//! The device-side work is two adb calls whose failures used to vanish:
//! the force-stop's result was dropped and a forward whose removal failed
//! was filtered out of the list it printed. Each answer is kept here and
//! turned into one verdict, and the ledger row goes only when the
//! verdict is that everything stopped.

use std::io;
use std::process::Output;

use smix_lease::store::{LeaseDir, LeaseError};

use super::{DEFAULT_ANDROID_PORT, TEST_PACKAGE, adb};
use crate::holder_gate::DownError;

/// The forwards onto the runner's device port, after an attempt to
/// remove them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ForwardReceipt {
    /// Host ports whose forward was removed.
    pub closed: Vec<u16>,
    /// Host ports whose removal failed, with what adb said.
    pub failed: Vec<(u16, String)>,
    /// Why the forward list itself could not be read; nothing was
    /// removed then.
    pub unread: Option<String>,
}

/// Host ports this serial forwards to the runner's device port, read
/// out of `adb forward --list`.
///
/// Not derived from the caller's port: the host side of the forward is
/// whatever `up` was asked for, and a `down` that has lost its workspace
/// state would close a port nobody opened while the real one keeps
/// forwarding into a dead runner. The device side is fixed, so it is the
/// thing worth matching on.
pub(crate) fn our_forward_ports(list: &str, serial: &str) -> Vec<u16> {
    let device_side = format!("tcp:{DEFAULT_ANDROID_PORT}");
    list.lines()
        .filter_map(|line| {
            let mut f = line.split_whitespace();
            let (dev, host, remote) = (f.next()?, f.next()?, f.next()?);
            (dev == serial && remote == device_side)
                .then(|| host.strip_prefix("tcp:")?.parse().ok())
                .flatten()
        })
        .collect()
}

/// Remove each of this serial's forwards onto the runner, given the
/// answer to `adb forward --list` and a way to remove one.
pub fn forward_receipt(
    serial: &str,
    list: Result<Output, io::Error>,
    removed: impl Fn(u16) -> Result<(), String>,
) -> ForwardReceipt {
    let out = match list {
        Ok(out) => out,
        Err(e) => {
            return ForwardReceipt {
                unread: Some(format!(
                    "could not run `adb -s {serial} forward --list`: {e}"
                )),
                ..ForwardReceipt::default()
            };
        }
    };
    if !out.status.success() {
        return ForwardReceipt {
            unread: Some(format!(
                "`adb -s {serial} forward --list` exited {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            )),
            ..ForwardReceipt::default()
        };
    }
    let mut receipt = ForwardReceipt::default();
    for port in our_forward_ports(&String::from_utf8_lossy(&out.stdout), serial) {
        match removed(port) {
            Ok(()) => receipt.closed.push(port),
            Err(why) => receipt.failed.push((port, why)),
        }
    }
    receipt
}

pub(crate) fn remove_our_forwards(serial: &str) -> ForwardReceipt {
    forward_receipt(
        serial,
        adb(serial).args(["forward", "--list"]).output(),
        |port| remove_forward(serial, port),
    )
}

/// `adb forward --remove tcp:<port>` on this serial, read back.
fn remove_forward(serial: &str, port: u16) -> Result<(), String> {
    let out = adb(serial)
        .args(["forward", "--remove", &format!("tcp:{port}")])
        .output()
        .map_err(|e| format!("could not run `adb -s {serial} forward --remove tcp:{port}`: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "`adb -s {serial} forward --remove tcp:{port}` exited {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// `am force-stop` on the instrumentation package, read back.
pub(crate) fn force_stop(serial: &str) -> Result<(), String> {
    let out = adb(serial)
        .args(["shell", "am", "force-stop", TEST_PACKAGE])
        .output()
        .map_err(|e| {
            format!("could not run `adb -s {serial} shell am force-stop {TEST_PACKAGE}`: {e}")
        })?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "`adb -s {serial} shell am force-stop {TEST_PACKAGE}` exited {}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// What `down` says: the closed ports when everything stopped, every
/// part that did not otherwise.
pub fn down_verdict(
    serial: &str,
    force_stop: Result<(), String>,
    forwards: &ForwardReceipt,
) -> Result<String, DownError> {
    let mut wrong = Vec::new();
    if let Err(why) = force_stop {
        wrong.push(format!(
            "the runner on {serial} was not stopped (am force-stop {TEST_PACKAGE}): {why}"
        ));
    }
    if let Some(why) = &forwards.unread {
        wrong.push(format!(
            "the forwards on {serial} could not be listed: {why}"
        ));
    }
    for (port, why) in &forwards.failed {
        wrong.push(format!("host port {port} is still forwarded: {why}"));
    }
    if wrong.is_empty() {
        return Ok(closed_line(serial, &forwards.closed));
    }
    if !forwards.closed.is_empty() {
        wrong.push(closed_line(serial, &forwards.closed));
    }
    wrong.push("the ledger row is kept so the next `runner down` sees it".to_string());
    Err(DownError::Failed(format!(
        "runner down on {serial} did not finish:\n  {}",
        wrong.join("\n  ")
    )))
}

fn closed_line(serial: &str, closed: &[u16]) -> String {
    match closed {
        [] => format!("runner down: device={serial} — no forward to close"),
        ports => format!(
            "runner down: device={serial} host port{} {} closed",
            if ports.len() == 1 { "" } else { "s" },
            ports
                .iter()
                .map(u16::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Drop the device's `AndroidRunner` row when `down` stopped everything,
/// and keep it when it did not: the row is how the next `runner down`
/// finds what is still running.
pub fn settle_android_rows(
    leases: &LeaseDir,
    serial: &str,
    verdict: &Result<String, DownError>,
) -> Result<(), LeaseError> {
    if verdict.is_err() {
        return Ok(());
    }
    smix_lease::store::drop_resource_kind(
        leases,
        serial,
        &smix_lease::Resource::AndroidRunner {
            port: 0,
            serial: String::new(),
            proc: smix_lease::store::identify_self(),
            bundle: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    fn output(code: i32, stdout: &str) -> Output {
        Output {
            status: std::process::ExitStatus::from_raw(code << 8),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"adb: error".to_vec(),
        }
    }

    const LIST: &str = "emulator-5554 tcp:22093 tcp:28080\n\
                        emulator-5554 tcp:22094 tcp:28080\n\
                        emulator-5554 tcp:9999 tcp:5037\n";

    #[test]
    fn forwards_are_matched_by_the_device_side_not_the_caller_s_port() {
        let list = "emulator-5554 tcp:22093 tcp:28080\n\
                    emulator-5554 tcp:9999 tcp:5037\n\
                    emulator-5556 tcp:28080 tcp:28080\n";
        assert_eq!(our_forward_ports(list, "emulator-5554"), vec![22093]);
        assert_eq!(our_forward_ports(list, "emulator-5556"), vec![28080]);
        assert!(our_forward_ports(list, "emulator-9999").is_empty());
    }

    #[test]
    fn a_list_that_could_not_be_run_is_unread_not_empty() {
        let r = forward_receipt(
            "emulator-5554",
            Err(io::Error::new(io::ErrorKind::NotFound, "no adb")),
            |_| Ok(()),
        );
        assert!(
            r.unread.as_deref().is_some_and(|w| w.contains("no adb")),
            "expected the list to be unread with its reason, got {r:?}"
        );
        assert!(r.closed.is_empty(), "{r:?}");
    }

    #[test]
    fn a_list_that_exited_non_zero_is_not_parsed() {
        let r = forward_receipt("emulator-5554", Ok(output(1, LIST)), |_| Ok(()));
        assert!(
            r.unread.is_some(),
            "expected a non-zero list to be unread, got {r:?}"
        );
        assert!(
            r.closed.is_empty(),
            "stdout of a failed list was parsed: {r:?}"
        );
    }

    #[test]
    fn a_removal_that_failed_is_named_with_its_reason() {
        let r = forward_receipt("emulator-5554", Ok(output(0, LIST)), |p| {
            if p == 22094 {
                Err("device offline".into())
            } else {
                Ok(())
            }
        });
        assert_eq!(r.closed, vec![22093], "{r:?}");
        assert_eq!(
            r.failed,
            vec![(22094, "device offline".to_string())],
            "{r:?}"
        );
        assert_eq!(r.unread, None, "{r:?}");
    }

    fn all_closed() -> ForwardReceipt {
        ForwardReceipt {
            closed: vec![22093, 22094],
            ..ForwardReceipt::default()
        }
    }

    #[test]
    fn a_force_stop_that_failed_fails_down() {
        let v = down_verdict("emulator-5554", Err("exit 255".into()), &all_closed());
        let Err(DownError::Failed(text)) = v else {
            panic!("expected Failed, got {v:?}");
        };
        assert!(text.contains("emulator-5554"), "{text}");
        assert!(text.contains("am force-stop"), "{text}");
    }

    #[test]
    fn a_forward_left_open_fails_down() {
        let failed = ForwardReceipt {
            closed: vec![22093],
            failed: vec![(22094, "device offline".into())],
            unread: None,
        };
        let v = down_verdict("emulator-5554", Ok(()), &failed);
        let Err(DownError::Failed(text)) = v else {
            panic!("expected Failed, got {v:?}");
        };
        assert!(
            text.contains("22094") && text.contains("device offline"),
            "{text}"
        );

        let unread = ForwardReceipt {
            unread: Some("adb not found".into()),
            ..ForwardReceipt::default()
        };
        let v = down_verdict("emulator-5554", Ok(()), &unread);
        assert!(
            matches!(&v, Err(DownError::Failed(t)) if t.contains("adb not found")),
            "expected Failed, got {v:?}"
        );
    }

    #[test]
    fn everything_stopped_names_the_closed_ports() {
        let v = down_verdict("emulator-5554", Ok(()), &all_closed());
        assert_eq!(
            v,
            Ok("runner down: device=emulator-5554 host ports 22093, 22094 closed".to_string())
        );
        let none = down_verdict("emulator-5554", Ok(()), &ForwardReceipt::default());
        assert_eq!(
            none,
            Ok("runner down: device=emulator-5554 — no forward to close".to_string())
        );
    }
}
