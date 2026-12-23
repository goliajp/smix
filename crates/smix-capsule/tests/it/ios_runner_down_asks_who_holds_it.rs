//! Whose run is on the simulator behind this port? The question iOS
//! `runner down` did not ask.
//!
//! It found the runner by port and stopped it. The ledger records who is
//! driving the device -- a `smix run`, an MCP session, an SDK process --
//! and nothing on this path read it, so a second session's `down` on the
//! same port ended the first one's run. Driven against a fabricated
//! ledger: the only other way to watch it fail is to let it through.

use smix_capsule::holder_gate::{DownError, ios_gate};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};

const UDID: &str = "0F0F0F0F-1111-2222-3333-444444444444";
const PORT: u16 = 22187;

fn runner_on(dir: &LeaseDir, port: u16, holder: ProcIdentity) {
    smix_lease::store::add_resource(
        dir,
        UDID,
        Resource::Runner {
            port,
            proc: ProcIdentity {
                pid: 999_999,
                started_at: "Thu Sep 24 10:00:00 2026".into(),
                cmd: "xcodebuild test".into(),
            },
            bundle: None,
            log: None,
        },
    )
    .expect("record the runner");
    smix_lease::store::set_holder(dir, UDID, holder).expect("record the holder");
}

fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    // read it once it is `sleep`: between fork and exec the child's
    // command line is still this test binary's, and a loaded machine
    // (measured on a 24-core runner) catches it there
    let deadline = smix_adb::wait::Deadline::after(std::time::Duration::from_secs(5));
    let identity = loop {
        let look = deadline.look();
        let id = smix_lease::holder::identify_checked(child.id())
            .expect("the table answers")
            .expect("identify the stranger");
        if id.cmd.contains("sleep") || deadline.passed_by(look) {
            break id;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    (child, identity)
}

#[test]
fn a_live_driver_that_is_not_us_is_named() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    runner_on(&leases, PORT, stranger.clone());

    let refused = ios_gate(&leases, PORT, false);
    let taken = ios_gate(&leases, PORT, true);
    let _ = child.kill();
    let _ = child.wait();
    let Err(DownError::Refused { why: text, .. }) = refused else {
        panic!("expected a refusal for a live driver that is not us, got {refused:?}");
    };
    assert!(text.contains(&format!("pid {}", stranger.pid)), "{text}");
    assert!(
        text.contains("sleep"),
        "the refusal names whose run it is: {text}"
    );
    assert_eq!(
        taken.map(|st| st.map(|st| st.udid)),
        Ok(Some(UDID.to_string())),
        "--take-over replaces a holder that was read"
    );
}

#[test]
fn a_driver_that_has_exited_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    let _ = child.kill();
    let _ = child.wait();
    runner_on(&leases, PORT, stranger);

    // `runner up` and `smix run` both exit before the teardown that
    // follows them; refusing here would refuse every ordinary run.
    assert!(
        ios_gate(&leases, PORT, false)
            .expect("nothing to refuse")
            .is_some_and(|st| st.udid == UDID)
    );
}

#[test]
fn we_are_not_a_stranger_to_ourselves() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    runner_on(&leases, PORT, smix_lease::store::identify_self());
    assert!(
        ios_gate(&leases, PORT, false)
            .expect("nothing to refuse")
            .is_some_and(|st| st.udid == UDID)
    );
}

#[test]
fn only_the_device_behind_the_asked_port_counts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    runner_on(&leases, PORT, stranger);

    // Somebody is driving the simulator on 22187; the runner on 22087 is
    // another device's, and theirs is no reason to keep it.
    assert!(
        ios_gate(&leases, 22087, false)
            .expect("nothing to refuse")
            .is_none()
    );

    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn a_ledger_that_cannot_be_read_stops_down_even_with_take_over() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let ledger = dir.path().join(format!("{UDID}.json"));
    std::fs::write(&ledger, "{not json").expect("write");

    for take_over in [false, true] {
        let gate = ios_gate(&leases, PORT, take_over);
        let Err(DownError::Refused { why: text, .. }) = gate else {
            panic!("expected refusal with take_over={take_over}, got {gate:?}");
        };
        for needle in [
            &format!("port {PORT}"),
            UDID,
            "smix status --device",
            &format!("cat {}", ledger.display()),
            "--take-over",
        ] {
            assert!(text.contains(needle), "{needle:?} missing from: {text}");
        }
    }
}

#[test]
fn a_ledger_directory_that_cannot_be_listed_stops_down() {
    let dir = tempfile::tempdir().expect("tempdir");
    let not_a_dir = dir.path().join("leases");
    std::fs::write(&not_a_dir, "a file where the ledgers should be").expect("write");
    let leases = LeaseDir::at(&not_a_dir);
    let found =
        smix_capsule::runner_state::find(&leases, smix_capsule::runner_state::Lookup::Port(PORT));
    assert!(
        found
            .as_ref()
            .is_err_and(|e| e.contains(&not_a_dir.display().to_string())),
        "expected Err naming {}, got {found:?}",
        not_a_dir.display()
    );
    let gate = ios_gate(&leases, PORT, false);
    let Err(DownError::Refused { why: text, .. }) = gate else {
        panic!("expected a refusal, got {gate:?}");
    };
    // no ledger can be named, so the command names no device
    assert!(text.ends_with("Check by hand: `smix status`."), "{text}");
}

fn forward_on(dir: &LeaseDir, proc: ProcIdentity) {
    smix_lease::store::add_resource(
        dir,
        UDID,
        Resource::PortForward {
            local_port: PORT,
            device_port: PORT,
            proc,
        },
    )
    .expect("record the forward");
}

fn has_forward(dir: &LeaseDir) -> bool {
    smix_lease::store::read(dir, UDID)
        .expect("read")
        .is_some_and(|l| {
            l.known_resources()
                .any(|r| matches!(r, Resource::PortForward { .. }))
        })
}

#[test]
fn a_ledger_unreadable_at_the_forward_stage_fails_down_and_keeps_the_row() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    forward_on(&leases, stranger);
    let ledger = dir.path().join(format!("{UDID}.json"));
    let good = std::fs::read(&ledger).expect("read the ledger");
    std::fs::write(&ledger, "{not json").expect("write");

    let stopped = smix_capsule::runner_rows::stop_forwards(&leases, UDID);
    std::fs::write(&ledger, &good).expect("put the ledger back");
    let kept = has_forward(&leases);
    let _ = child.kill();
    let _ = child.wait();
    let Err(DownError::Failed(text)) = stopped else {
        panic!("expected Failed for an unreadable ledger, got {stopped:?}");
    };
    assert!(
        text.contains(&ledger.display().to_string()),
        "the failure names the ledger: {text}"
    );
    assert!(
        kept,
        "the forward row was dropped although nothing was stopped"
    );
}

#[test]
fn a_forwarder_that_has_exited_is_closed_and_its_row_dropped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, gone) = a_live_stranger();
    let _ = child.kill();
    let _ = child.wait();
    forward_on(&leases, gone);
    assert!(has_forward(&leases), "the row is there before down");

    let said = smix_capsule::runner_rows::stop_forwards(&leases, UDID).expect("closed");
    assert!(
        said.iter()
            .any(|l| l.contains(&format!("port forward on {PORT}"))),
        "{said:?}"
    );
    assert!(
        !has_forward(&leases),
        "the forward row is gone once it is closed"
    );
}

// red when the holder check of a forward on a device somebody else drives
// is turned into text and so into a failure
#[test]
fn a_forward_on_a_device_another_process_drives_is_refused_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let leases = LeaseDir::at(dir.path());
    let (mut child, stranger) = a_live_stranger();
    forward_on(&leases, stranger.clone());
    smix_lease::store::set_holder(&leases, UDID, stranger).expect("the stranger holds it");

    let stopped = smix_capsule::runner_rows::stop_forwards(&leases, UDID);
    let kept = has_forward(&leases);
    let _ = child.kill();
    let _ = child.wait();
    let Err(DownError::Refused { device, why }) = stopped else {
        panic!("expected a refusal, got {stopped:?}");
    };
    assert_eq!(device.as_deref(), Some(UDID));
    assert!(why.contains("a device another process is driving"), "{why}");
    assert!(
        kept,
        "the forward row was dropped although nothing was stopped"
    );
}
