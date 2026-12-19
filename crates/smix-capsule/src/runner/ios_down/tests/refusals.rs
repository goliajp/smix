//! Every refusal a port's teardown meets stays a refusal, naming its device,
//! with what went wrong before it first; nothing here signals anything.

use super::*;
use crate::runner::HealthRead;
use crate::runner::ios_down::unrecorded::PortSessions;
use crate::runner_view::Session;

type Sent = Vec<(u32, String)>;

/// `down_impl` against a port whose sessions are `survey` and whose
/// `GET /health` is refused, with every signal it would send kept.
fn quietly(
    leases: &LeaseDir,
    survey: &dyn Fn(u16) -> PortSessions,
    refusal: Option<&TargetRefusal<'_>>,
) -> (Result<Option<(u32, i64)>, DownError>, Sent) {
    let mut sent = Vec::new();
    let result = {
        let mut send = |pid: u32, signal: &str| {
            sent.push((pid, signal.to_string()));
            Ok(())
        };
        let mut probes = PortProbes {
            survey,
            health_ok: &|_| false,
            read_health: &|_| HealthRead::Refused,
            signal: &mut send,
        };
        down_impl(
            leases,
            Named::Port(PORT),
            false,
            false,
            refusal,
            &mut probes,
        )
        .map(|s| s.runner)
    };
    (result, sent)
}

fn nobody(port: u16) -> PortSessions {
    panic!("the sessions on port {port} were asked for")
}

fn forward(port: u16, proc: &ProcIdentity) -> Resource {
    Resource::PortForward {
        local_port: port,
        device_port: port,
        proc: proc.clone(),
    }
}

/// A `sleep` this test starts, once it reads as `sleep`: between fork and
/// exec the child's command line is still this test binary's.
fn a_live_stranger() -> (std::process::Child, ProcIdentity) {
    let child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    let deadline = Deadline::after(std::time::Duration::from_secs(5));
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

fn refusal_of(result: Result<Option<(u32, i64)>, DownError>) -> (Option<String>, String) {
    match result {
        Err(DownError::Refused { device, why }) => (device, why),
        other => panic!("not a refusal: {other:?}"),
    }
}

// red when the port of a recorded runner takes a colleague's earlier
// `xcodebuild test` of the same device for that runner's session
#[test]
fn a_recorded_runner_leaves_a_colleagues_earlier_build_alone_through_down_impl() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    add_resource(&leases, UDID, runner_row(&stand_in("original"))).expect("record the runner");
    let colleague = |_: u16| PortSessions {
        sessions: vec![Session::Pid(4100)],
        device: Some(UDID.into()),
        not_asked: Vec::new(),
    };
    let (result, sent) = quietly(&leases, &colleague, None);
    assert_eq!((result, sent), (Ok(None), Vec::new()));
}

// red when a device left alone after a forward that could not be settled
// turns into a failure, which the plans that read it go on past
#[test]
fn a_device_left_alone_after_a_problem_is_a_refusal_with_the_problem_first() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    let gone = stand_in("departed");
    for udid in ["FORWARD-CHANGED", "FORWARD-PROTECTED"] {
        add_resource(&leases, udid, forward(PORT, &gone)).expect("write a forward");
        set_holder(&leases, udid, gone.clone()).expect("record the departed holder");
    }
    let changed = Cell::new(false);
    let scope = |udid: &str| match udid {
        "FORWARD-CHANGED" => {
            if !changed.replace(true) {
                set_holder(&leases, udid, stand_in("another departed"))
                    .expect("another run takes the ledger");
            }
            None
        }
        "FORWARD-PROTECTED" => Some("a scope of another run holds it".to_string()),
        other => panic!("unexpected device {other}"),
    };
    let (result, sent) = quietly(&leases, &nobody, Some(&scope));
    assert_eq!(sent, []);
    let (device, why) = refusal_of(result);
    assert_eq!(device.as_deref(), Some("FORWARD-PROTECTED"));
    assert!(
        why.starts_with("the port forward on FORWARD-CHANGED was left alone"),
        "{why}"
    );
    assert!(why.ends_with("a scope of another run holds it"), "{why}");
}

// red when a recheck that refuses the recorded runner's forward is turned
// into text and so into a failure
#[test]
fn a_recheck_that_refuses_a_recorded_runners_forward_stays_a_refusal() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    add_resource(&leases, UDID, runner_row(&stand_in("original"))).expect("record the runner");
    add_resource(&leases, UDID, forward(PORT + 1, &stand_in("forwarder")))
        .expect("record its forward");
    let checks = Cell::new(0);
    let scope = |udid: &str| {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            let mut lease = read(&leases, udid).expect("read").expect("lease");
            lease.acquired_at = "2000-01-01T00:00:00Z".into();
            store::write(&leases, &lease).expect("another run takes the ledger");
        }
        None
    };
    let (result, sent) = quietly(&leases, &nobody, Some(&scope));
    assert_eq!(sent, []);
    let (device, why) = refusal_of(result);
    assert_eq!(device.as_deref(), Some(UDID));
    assert!(
        why.contains("the runner, supervisor or lease changed"),
        "{why}"
    );
}

// red when the holder check of a forward on a device another process
// drives is turned into text and so into a failure
#[test]
fn a_forward_on_a_device_another_process_drives_is_a_refusal() {
    let tmp = tempfile::tempdir().expect("a disposable machine directory");
    let leases = LeaseDir::at(tmp.path().join("leases"));
    let (mut child, stranger) = a_live_stranger();
    add_resource(&leases, UDID, forward(PORT, &stand_in("forwarder"))).expect("write a forward");
    set_holder(&leases, UDID, stranger).expect("the stranger holds the device");
    // the port is surveyed only once the forward's refusal is lost
    let (result, sent) = quietly(&leases, &|_| PortSessions::default(), Some(&|_| None));
    child.kill().expect("end the stranger this test started");
    child.wait().expect("reap");
    assert_eq!(sent, []);
    let (device, why) = refusal_of(result);
    assert_eq!(device.as_deref(), Some(UDID));
    assert!(why.contains("a device another process is driving"), "{why}");
    let kept = read(&leases, UDID)
        .expect("read")
        .expect("the ledger stays");
    assert_eq!(kept.known_resources().count(), 1, "{kept:?}");
}
