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
    let Err(DownError::Refused(text)) = refused else {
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
        let Err(DownError::Refused(text)) = gate else {
            panic!("expected refusal with take_over={take_over}, got {gate:?}");
        };
        for needle in [
            &format!("port {PORT}"),
            UDID,
            "smix lease list",
            &format!("cat {}", ledger.display()),
            "--take-over",
        ] {
            assert!(text.contains(needle), "{needle:?} missing from: {text}");
        }
    }
}
