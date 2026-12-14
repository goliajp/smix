//! What an Android `runner down` closed, and the sentence it says about it.
//!
//! The device-side work is two adb calls whose failures used to vanish:
//! the force-stop's result was dropped and a forward whose removal failed
//! was filtered out of the list it printed. Each answer is kept here and
//! turned into one verdict, and the ledger row goes only when the
//! verdict is that everything stopped.

use std::process::Output;

use smix_adb::NoAnswer;
use smix_adb::bounded::Unfinished;
use smix_lease::store::{LeaseDir, LeaseError};

use super::{DEFAULT_ANDROID_PORT, TEST_PACKAGE};
use crate::holder_gate::DownError;

/// The forwards onto the runner's device port, after an attempt to
/// remove them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForwardReceipt {
    /// Host ports whose forward was removed.
    pub closed: Vec<u16>,
    /// Host ports whose removal failed, with what adb said.
    pub failed: Vec<(u16, NoAnswer)>,
    /// Why the forward list itself could not be read; nothing was
    /// removed then.
    pub unread: Option<NoAnswer>,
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
    list: Result<Output, Unfinished>,
    removed: impl Fn(u16) -> Result<(), NoAnswer>,
) -> ForwardReceipt {
    forward_receipt_guarded(serial, list, removed, || None).0
}

fn forward_receipt_guarded(
    serial: &str,
    list: Result<Output, Unfinished>,
    removed: impl Fn(u16) -> Result<(), NoAnswer>,
    refusal: impl Fn() -> Option<String>,
) -> (ForwardReceipt, Option<String>) {
    let command = format!("adb -s {serial} forward --list");
    let out = match list {
        Ok(out) => out,
        Err(e) => {
            return (
                ForwardReceipt {
                    unread: Some(NoAnswer::unfinished(command, e)),
                    ..ForwardReceipt::default()
                },
                None,
            );
        }
    };
    if !out.status.success() {
        return (
            ForwardReceipt {
                unread: Some(NoAnswer::exited(command, &out)),
                ..ForwardReceipt::default()
            },
            None,
        );
    }
    let mut receipt = ForwardReceipt::default();
    for port in our_forward_ports(&String::from_utf8_lossy(&out.stdout), serial) {
        if let Some(why) = refusal() {
            return (receipt, Some(why));
        }
        match removed(port) {
            Ok(()) => receipt.closed.push(port),
            Err(why) => receipt.failed.push((port, why)),
        }
    }
    (receipt, None)
}

pub(crate) fn remove_our_forwards(serial: &str) -> ForwardReceipt {
    remove_our_forwards_guarded(serial, || None).0
}

pub(crate) fn remove_our_forwards_guarded(
    serial: &str,
    refusal: impl Fn() -> Option<String>,
) -> (ForwardReceipt, Option<String>) {
    forward_receipt_guarded(
        serial,
        smix_adb::forwarding::list(serial),
        |port| smix_adb::forwarding::remove(serial, port),
        refusal,
    )
}

/// `am force-stop` on the instrumentation package, read back.
pub(crate) fn force_stop(serial: &str) -> Result<(), NoAnswer> {
    smix_adb::packages::force_stop(serial, TEST_PACKAGE)
}

/// What `down` says: the closed ports when everything stopped, every
/// part that did not otherwise.
pub fn down_verdict(
    serial: &str,
    force_stop: Result<(), NoAnswer>,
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

    /// adb ending a command in failure, in its own words.
    fn offline() -> NoAnswer {
        let mut out = output(1, "");
        out.stderr = b"device offline".to_vec();
        NoAnswer::exited("adb forward --remove tcp:22094", &out)
    }

    const LIST: &str = "emulator-6554 tcp:22093 tcp:28080\n\
                        emulator-6554 tcp:22094 tcp:28080\n\
                        emulator-6554 tcp:9999 tcp:5037\n";

    #[test]
    fn a_scope_change_between_forward_removals_keeps_the_remaining_route() {
        let last_removed = std::cell::Cell::new(None);
        let (receipt, denied) = forward_receipt_guarded(
            "emulator-6554",
            Ok(output(0, LIST)),
            |port| {
                last_removed.set(Some(port));
                Ok(())
            },
            || last_removed.get().map(|_| "scope taken".to_string()),
        );
        assert_eq!(last_removed.get(), Some(22093));
        assert_eq!(receipt.closed, vec![22093]);
        assert_eq!(denied.as_deref(), Some("scope taken"));
    }

    #[test]
    fn forwards_are_matched_by_the_device_side_not_the_caller_s_port() {
        let list = "emulator-6554 tcp:22093 tcp:28080\n\
                    emulator-6554 tcp:9999 tcp:5037\n\
                    emulator-6556 tcp:28080 tcp:28080\n";
        assert_eq!(our_forward_ports(list, "emulator-6554"), vec![22093]);
        assert_eq!(our_forward_ports(list, "emulator-6556"), vec![28080]);
        assert!(our_forward_ports(list, "emulator-9999").is_empty());
    }

    #[test]
    fn a_list_that_could_not_be_run_is_unread_not_empty() {
        let r = forward_receipt(
            "emulator-6554",
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no adb").into()),
            |_| Ok(()),
        );
        assert!(
            r.unread
                .as_ref()
                .is_some_and(|w| !w.ran() && w.to_string().contains("no adb")),
            "expected the list to be unread with its reason, got {r:?}"
        );
        assert!(r.closed.is_empty(), "{r:?}");
    }

    #[test]
    fn a_list_that_exited_non_zero_is_not_parsed() {
        let r = forward_receipt("emulator-6554", Ok(output(1, LIST)), |_| Ok(()));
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
        let r = forward_receipt("emulator-6554", Ok(output(0, LIST)), |p| {
            if p == 22094 { Err(offline()) } else { Ok(()) }
        });
        assert_eq!(r.closed, vec![22093], "{r:?}");
        assert_eq!(r.failed, vec![(22094, offline())], "{r:?}");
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
        let v = down_verdict("emulator-6554", Err(offline()), &all_closed());
        let Err(DownError::Failed(text)) = v else {
            panic!("expected Failed, got {v:?}");
        };
        assert!(text.contains("emulator-6554"), "{text}");
        assert!(text.contains("am force-stop"), "{text}");
    }

    #[test]
    fn a_forward_left_open_fails_down() {
        let failed = ForwardReceipt {
            closed: vec![22093],
            failed: vec![(22094, offline())],
            unread: None,
        };
        let v = down_verdict("emulator-6554", Ok(()), &failed);
        let Err(DownError::Failed(text)) = v else {
            panic!("expected Failed, got {v:?}");
        };
        assert!(
            text.contains("22094") && text.contains("device offline"),
            "{text}"
        );

        let unread = ForwardReceipt {
            unread: Some(NoAnswer::not_run(
                "adb forward --list",
                &std::io::Error::new(std::io::ErrorKind::NotFound, "adb not found"),
            )),
            ..ForwardReceipt::default()
        };
        let v = down_verdict("emulator-6554", Ok(()), &unread);
        assert!(
            matches!(&v, Err(DownError::Failed(t)) if t.contains("adb not found")),
            "expected Failed, got {v:?}"
        );
    }

    #[test]
    fn everything_stopped_names_the_closed_ports() {
        let v = down_verdict("emulator-6554", Ok(()), &all_closed());
        assert_eq!(
            v,
            Ok("runner down: device=emulator-6554 host ports 22093, 22094 closed".to_string())
        );
        let none = down_verdict("emulator-6554", Ok(()), &ForwardReceipt::default());
        assert_eq!(
            none,
            Ok("runner down: device=emulator-6554 — no forward to close".to_string())
        );
    }
}
