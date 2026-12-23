//! What `lease reconcile` left on a device that the next command may take:
//! each row of its ledger, and why it was not closed.

use serde::Serialize;
use smix_capsule::runner::{HealthDetail, health_detail};
use smix_lease::store::LeaseDir;
use smix_lease::{Lease, ProcIdentity, Resource, kept_because, process_of, served_port};

/// One row left in the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Kept {
    pub(super) device: String,
    pub(super) kind: String,
    /// The process the row names, while it is still that process.
    pub(super) pid: Option<u32>,
    pub(super) port: Option<u16>,
    /// What the runner on `port` says of its own start.
    pub(super) started_at_ms: Option<u64>,
    pub(super) why: &'static str,
}

/// The rows `lease` keeps, in its order.
pub(super) fn rows(leases: &LeaseDir, lease: &Lease) -> Vec<Kept> {
    lease
        .known_resources()
        .filter_map(|r| {
            let why = kept_because(r)?;
            let running = process_of(r).filter(|p| still_runs(p));
            Some(Kept {
                device: lease.device_id.clone(),
                kind: smix_lease::owners::kind_of(r),
                pid: running.map(|p| p.pid),
                port: served_port(r),
                started_at_ms: running.and_then(|_| runner_start(leases, &lease.device_id, r)),
                why,
            })
        })
        .collect()
}

/// Whether `proc` is there and is the process the row recorded; a pid
/// handed out again is another process, and a table that cannot be read
/// says neither.
fn still_runs(proc: &ProcIdentity) -> bool {
    smix_lease::holder::probe_checked(proc)
        .is_ok_and(|probe| probe.pid_exists && probe.identity_matches)
}

/// When the service of a runner's row began serving. A port another
/// device's ledger records too may be answered by that one, so it is not
/// asked.
fn runner_start(leases: &LeaseDir, device: &str, r: &Resource) -> Option<u64> {
    let (Resource::Runner { port, .. } | Resource::AndroidRunner { port, .. }) = r else {
        return None;
    };
    let on = smix_capsule::runner_rows::live_on_port_except(leases, *port, device);
    if on.first().is_some() {
        return None;
    }
    match health_detail(*port) {
        HealthDetail::Said(health) => health.started_at_ms,
        HealthDetail::NoAnswer | HealthDetail::CutShort => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smix_lease::{Row, store};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::process::{Child, Command};

    const DEVICE: &str = "UDID-KEPT";

    /// A port whose every request is answered with a start of `ms`.
    fn says_its_start(ms: u64) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&stream)
                    .read_line(&mut line)
                    .expect("a request line");
                let body = format!(r#"{{"ok":true,"startedAtMs":{ms}}}"#);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .expect("answer");
            }
        });
        port
    }

    fn identity(child: &Child) -> ProcIdentity {
        smix_lease::holder::identify_checked(child.id())
            .expect("the process table answers")
            .expect("it was just started")
    }

    fn sleeping() -> Child {
        Command::new("sleep")
            .arg("600")
            .spawn()
            .expect("a stand-in process")
    }

    fn ended() -> ProcIdentity {
        let mut child = sleeping();
        let proc = identity(&child);
        child.kill().expect("end this test's own child");
        child.wait().expect("reap it");
        proc
    }

    fn runner(port: u16, proc: ProcIdentity) -> Resource {
        Resource::Runner {
            port,
            proc,
            bundle: None,
            log: None,
        }
    }

    // red when a row names its recorded pid, or asks /health, after its process ended
    #[test]
    fn a_row_whose_process_ended_names_no_process_and_no_start() {
        let dir = tempfile::tempdir().expect("a directory");
        let leases = LeaseDir::at(dir.path());
        let mut live = sleeping();
        let (up, gone) = (says_its_start(1000), says_its_start(2000));
        let rows = [
            runner(up, identity(&live)),
            Resource::PortForward {
                local_port: 7001,
                device_port: 7002,
                proc: ended(),
            },
        ];
        for row in rows {
            store::add_resource(&leases, DEVICE, row).expect("record a row");
        }
        // add_resource replaces a runner row, so the second is written in
        let mut lease = store::read(&leases, DEVICE)
            .expect("the ledger reads")
            .expect("a ledger");
        lease.resources.insert(1, Row::Known(runner(gone, ended())));
        store::write(&leases, &lease).expect("write the ledger");
        let kept = super::rows(&leases, &lease);
        live.kill().expect("end this test's own child");
        live.wait().expect("reap it");
        let said: Vec<_> = kept
            .iter()
            .map(|k| (k.kind.as_str(), k.pid, k.port, k.started_at_ms))
            .collect();
        assert_eq!(
            said,
            [
                ("runner", Some(live.id()), Some(up), Some(1000)),
                ("runner", None, Some(gone), None),
                ("portForward", None, Some(7001), None),
            ]
        );
    }
}
