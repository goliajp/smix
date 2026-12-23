//! The runners' half of `smix status`: what is listening here, next to
//! what the ledgers say was opened.
//!
//! Neither side alone answers it. A runner once held port 22087 while the
//! ledger the rule pointed at had no record of it: it was on the books the
//! whole time, in another workspace's books. So a runner no ledger names
//! is listed too, and each row says which side knows it. Nothing here
//! signals a process or writes a ledger.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use smix_capsule::runner_view::{self, Seen, Session};
use smix_lease::Lease;
use smix_lease::store::CheckoutLedgers;

use super::DeviceRow;

/// One runner: its port, its device, and which side knows about it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RunnerRow {
    pub(super) port: u16,
    pub(super) device_id: String,
    /// `both`, `ledger-only`, `process-gone`, `process-only`, `not-probed`
    /// or `unverifiable`.
    seen: &'static str,
    /// The process holding the socket.
    app_pid: Option<u32>,
    /// The process the ledger recorded.
    ledger_pid: Option<u32>,
    /// The session driving it now, when one was found.
    session_pid: Option<u32>,
    /// What else there is to say about how it was seen.
    note: Option<String>,
}

/// The checkout's ledgers that could be read, and a sentence for each that
/// could not: a ledger left out is a device a reader would take as free.
fn checkout_ledgers(dir: &CheckoutLedgers) -> (Vec<(String, Lease)>, Vec<String>) {
    let ids = match dir.device_ids() {
        Ok(ids) => ids,
        Err(e) => return (Vec::new(), vec![format!("{dir}: {e}")]),
    };
    let (mut read, mut unreadable) = (Vec::new(), Vec::new());
    for id in ids {
        match dir.read(&id) {
            Ok(Some(lease)) => read.push((id, lease)),
            Ok(None) => {}
            Err(e) => unreadable.push(format!("{dir}: {id}: {e}")),
        }
    }
    (read, unreadable)
}

/// Every runner on this machine, from `machine`'s ledgers and, when
/// `survey` says to look, the sockets that are listening; and what could
/// not be read on the way.
pub(super) fn read(machine: &[(String, Lease)], survey: bool) -> (Vec<RunnerRow>, Vec<String>) {
    // the tree underfoot, read for one purpose: to say which checkout has
    // a record of a runner this machine's ledgers do not
    let checkout_dir = std::env::current_dir()
        .ok()
        .and_then(|cwd| CheckoutLedgers::discover(&cwd));
    let (checkout, mut unreadable) = checkout_dir
        .as_ref()
        .map(checkout_ledgers)
        .unwrap_or_default();
    let seen = if survey {
        runner_view::survey()
    } else {
        runner_view::Survey::default()
    };
    unreadable.extend(seen.not_asked);
    // an Android runner has no listener to find: its recorded pid and
    // start time say whether it is still that process, and one the process
    // table could not answer for is neither alive nor gone
    let mut live_pids = HashSet::new();
    let mut unverifiable = HashMap::new();
    for proc in machine
        .iter()
        .flat_map(|(_, lease)| lease.known_resources())
        .filter_map(|r| match r {
            smix_lease::Resource::AndroidRunner { proc, .. } => Some(proc),
            _ => None,
        })
    {
        match smix_lease::holder::probe_checked(proc) {
            Ok(p) if p.pid_exists && p.identity_matches => {
                live_pids.insert(proc.pid);
            }
            Ok(_) => {}
            Err(e) => {
                unverifiable.insert(proc.pid, e.0);
            }
        }
    }
    let named_in = checkout_dir.map(|c| c.to_string());
    let rows = runner_view::attribute(machine, &seen.listeners, &checkout, &live_pids)
        .into_iter()
        .map(|r| row(r, &unverifiable, named_in.as_deref()))
        .collect();
    (rows, unreadable)
}

/// Leave out the runner rows that are only a ledger's word about a device
/// whose row the display rule left out: they are that device's, and
/// `--all` lists both. A runner that is running stays whatever its device.
pub(super) fn follow_devices(runners: &mut Vec<RunnerRow>, hidden: &[String]) {
    runners.retain(|r| {
        !(matches!(r.seen, "ledger-only" | "process-gone") && hidden.contains(&r.device_id))
    });
}

fn row(
    r: runner_view::RunnerRow,
    unverifiable: &HashMap<u32, String>,
    checkout: Option<&str>,
) -> RunnerRow {
    let mut out = RunnerRow {
        port: r.port,
        device_id: r.device_id,
        seen: "",
        app_pid: None,
        ledger_pid: None,
        session_pid: None,
        note: None,
    };
    match r.seen {
        Seen::Both {
            app_pid,
            ledger_session_pid,
            live_session,
        } => {
            out.seen = "both";
            out.app_pid = Some(app_pid);
            out.ledger_pid = Some(ledger_session_pid);
            // two pids for one runner is the healthy state; only a live
            // session that is not the one written down is worth a note
            out.note = match live_session {
                Session::Pid(live) => {
                    out.session_pid = Some(live);
                    (live != ledger_session_pid).then(|| {
                        format!("the session driving it now is pid {live}, not the one recorded")
                    })
                }
                Session::NotFound => Some(
                    "no session here answers for it: it keeps serving after the session \
                     that started it exits"
                        .into(),
                ),
                Session::Unclear(unclear) => Some(unclear.to_string()),
            };
        }
        Seen::LedgerOnly { ledger_pid } => {
            out.seen = "ledger-only";
            out.ledger_pid = Some(ledger_pid);
            out.note = Some("nothing is listening there".into());
        }
        Seen::ProcessGone { ledger_pid } => {
            out.ledger_pid = Some(ledger_pid);
            match unverifiable.get(&ledger_pid) {
                Some(why) => {
                    out.seen = "unverifiable";
                    out.note = Some(why.clone());
                }
                None => {
                    out.seen = "process-gone";
                    out.note = Some(
                        "the recorded process is no longer running; `smix lease prune` \
                         clears rows like this one"
                            .into(),
                    );
                }
            }
        }
        Seen::ProcessOnly {
            app_pid,
            session,
            named_by,
        } => {
            out.seen = "process-only";
            out.app_pid = Some(app_pid);
            let mut note: String = match (checkout, named_by) {
                (Some(c), Some(_)) => format!(
                    "this machine's ledgers have no record of it; {c} names this device, \
                     which is evidence about where to look, not authority"
                ),
                _ => "this machine's ledgers have no record of it".into(),
            };
            match session {
                Session::Pid(pid) => out.session_pid = Some(pid),
                Session::NotFound => {}
                Session::Unclear(unclear) => note = format!("{note}; {unclear}"),
            }
            out.note = Some(note);
        }
        Seen::NotProbed { ledger_pid, why } => {
            out.seen = "not-probed";
            out.ledger_pid = Some(ledger_pid);
            out.note = Some(why.into());
        }
    }
    out
}

/// One runner as a line of text.
pub(super) fn line(r: &RunnerRow) -> String {
    let mut out = format!(":{:<6} {:<40} {}", r.port, r.device_id, r.seen);
    for (what, pid) in [
        ("app pid", r.app_pid),
        ("ledger pid", r.ledger_pid),
        ("session pid", r.session_pid),
    ] {
        if let Some(pid) = pid {
            out.push_str(&format!(", {what} {pid}"));
        }
    }
    if let Some(note) = &r.note {
        out.push_str(&format!(" — {note}"));
    }
    out
}

/// Ask each runner the device's ledger names what it has open. A port
/// that reaches another device is refused before it is asked, so a stale
/// row cannot pass another device's sessions off as this one's.
pub(super) async fn ask_sessions(row: &mut DeviceRow) {
    let probe = match row.kind {
        "emulator" | "physical-android" => smix_target::port_owner::OwnerProbe::Android,
        _ => smix_target::port_owner::OwnerProbe::Ios,
    };
    let mut open = Vec::new();
    let mut answered = false;
    let mut unread = Vec::new();
    for port in &row.runner_ports {
        let client = smix_runner_client::HttpRunnerClient::new(*port)
            .with_port_owner_check(Some(row.id.clone()), probe.checker());
        match client.list_sessions().await {
            Ok(resp) => {
                answered = true;
                for session in resp.sessions {
                    let mut session = serde_json::to_value(session).expect("a session serializes");
                    session["runnerPort"] = (*port).into();
                    open.push(session);
                }
            }
            Err(e) => unread.push(format!("the runner on :{port} gave no sessions: {e}")),
        }
    }
    row.sessions = answered.then_some(open);
    row.sessions_unread = (!unread.is_empty()).then(|| unread.join("; "));
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_capsule::runner_view::Unclear;

    fn seen(seen: Seen) -> runner_view::RunnerRow {
        runner_view::RunnerRow {
            port: 22191,
            device_id: "UDID-A".into(),
            seen,
        }
    }

    #[test]
    fn a_runner_no_ledger_names_is_listed_and_says_so() {
        let r = row(
            seen(Seen::ProcessOnly {
                app_pid: 9,
                session: Session::NotFound,
                named_by: Some("UDID-A".into()),
            }),
            &HashMap::new(),
            Some("/tree/.smix/leases"),
        );
        let json = serde_json::to_value(&r).expect("json");
        assert_eq!(json["seen"], "process-only");
        assert_eq!(json["deviceId"], "UDID-A");
        assert_eq!(json["ledgerPid"], serde_json::Value::Null);
        let said = line(&r);
        assert!(said.contains("have no record of it"), "{said}");
        assert!(
            said.contains("/tree/.smix/leases names this device"),
            "{said}"
        );
    }

    // red when a session that may be another runner's is printed as this one's
    #[test]
    fn sessions_that_may_be_the_runner_s_are_named_and_none_is_its_own() {
        for (pids, said_of) in [
            (vec![40, 50], "two of them (session pids 40, 50), so which"),
            (vec![50], "two of them (session pid 50), so whether it"),
        ] {
            let unclear = || {
                Session::Unclear(Unclear {
                    pids: pids.clone(),
                    why: "two of them".into(),
                })
            };
            let rows = [
                Seen::Both {
                    app_pid: 9,
                    ledger_session_pid: 40,
                    live_session: unclear(),
                },
                Seen::ProcessOnly {
                    app_pid: 9,
                    session: unclear(),
                    named_by: None,
                },
            ];
            for of in rows {
                let r = row(seen(of), &HashMap::new(), None);
                assert_eq!(r.session_pid, None, "{r:?}");
                let said = line(&r);
                assert!(said.contains(said_of), "{said}");
            }
        }
    }

    #[test]
    fn a_runner_only_a_ledger_names_follows_its_hidden_device() {
        let mut rows: Vec<RunnerRow> = [
            Seen::LedgerOnly { ledger_pid: 1 },
            Seen::ProcessGone { ledger_pid: 2 },
            Seen::Both {
                app_pid: 3,
                ledger_session_pid: 3,
                live_session: Session::Pid(3),
            },
        ]
        .into_iter()
        .map(|s| row(seen(s), &HashMap::new(), None))
        .collect();
        follow_devices(&mut rows, &["UDID-OTHER".to_string()]);
        assert_eq!(rows.len(), 3, "a runner of a listed device was left out");
        follow_devices(&mut rows, &["UDID-A".to_string()]);
        let left: Vec<&str> = rows.iter().map(|r| r.seen).collect();
        assert_eq!(left, ["both"]);
    }

    #[test]
    fn a_checkout_ledger_that_cannot_be_read_is_said() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("UDID-BAD.json"), "{not json").expect("write");
        let (read, unreadable) = checkout_ledgers(&CheckoutLedgers::at(tmp.path().to_path_buf()));
        assert!(read.is_empty());
        assert_eq!(unreadable.len(), 1, "{unreadable:?}");
        assert!(
            unreadable[0].contains("UDID-BAD") && unreadable[0].contains("malformed"),
            "{unreadable:?}"
        );
    }

    #[test]
    fn a_process_that_could_not_be_checked_is_not_called_gone() {
        let why = HashMap::from([(7, "ps: EIO".to_string())]);
        let unknown = row(seen(Seen::ProcessGone { ledger_pid: 7 }), &why, None);
        assert_eq!(unknown.seen, "unverifiable");
        let gone = row(seen(Seen::ProcessGone { ledger_pid: 8 }), &why, None);
        assert_eq!(gone.seen, "process-gone");
        assert!(line(&gone).contains("smix lease prune"));
    }
}
