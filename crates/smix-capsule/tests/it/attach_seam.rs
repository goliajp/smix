//! The bring-up seam: `up_on_with` drives an injected attempter and
//! returns on the first `Attempt::Up`, threading the initial attach flag
//! (false) into the first attempt. This is the device-free half of C6d —
//! it pins that the seam is wired (a fake attempter reaches the loop and
//! its result decides the outcome) without a simulator. The "really
//! timed out → really attached" chain runs on a device in
//! `attach_on_device.rs` (`#[ignore]`), driven by the e2e script.

use std::path::Path;

use smix_capsule::runner::{
    Attempt, AttemptError, BringUpAttempter, RunnerTarget, UpError, UpOptions, up_on_with,
};

struct FakeUp {
    attach_flags: Vec<bool>,
}

impl BringUpAttempter for FakeUp {
    #[allow(clippy::too_many_arguments)]
    fn attempt(
        &mut self,
        _ledger: &smix_lease::store::LeaseDir,
        _root: &Path,
        _udid: &str,
        _port: u16,
        _bundle: Option<&str>,
        _runner_project: Option<&Path>,
        _target: RunnerTarget<'_>,
        _record_enabled: bool,
        _supervise: bool,
        attach: bool,
        _timeout_secs: u64,
    ) -> Result<Attempt, AttemptError> {
        self.attach_flags.push(attach);
        Ok(Attempt::Up {
            runner: this_process(),
        })
    }
}

fn this_process() -> smix_lease::ProcIdentity {
    smix_lease::store::identify_self()
}

#[test]
fn up_on_with_drives_the_attempter_and_returns_on_up() {
    let root = tempfile::tempdir().expect("tempdir");
    // A free port so the "already up" health short-circuit does not fire.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        l.local_addr().expect("addr").port()
    };
    let mut fake = FakeUp {
        attach_flags: Vec::new(),
    };
    let result = up_on_with(
        &mut fake,
        &smix_lease::store::LeaseDir::at(root.path().join("leases")),
        root.path(),
        "C6D-TEST-UDID",
        port,
        Some("jp.golia.smix.fixture"),
        None,
        UpOptions::default(),
        RunnerTarget::Simulator,
    );
    assert_eq!(
        result.expect("up_on_with returns on the attempter's Up"),
        Some(this_process()),
        "the process the attempt started is not given back"
    );
    assert_eq!(
        fake.attach_flags,
        vec![false],
        "the first bring-up is asked with attach=false (relaunch, not attach)"
    );
}

/// Without `--app` the runner would latch to the Settings app and report
/// it as the app under test, so `up` refuses before any bring-up starts.
#[test]
fn no_bundle_is_refused_before_any_attempt() {
    assert!(
        std::env::var_os("SMIX_RUNNER_UP_ALLOW_DEFAULT_BUNDLE").is_none(),
        "this test reads the default; the bypass variable must be unset"
    );
    let root = tempfile::tempdir().expect("tempdir");
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        l.local_addr().expect("addr").port()
    };
    let mut fake = FakeUp {
        attach_flags: Vec::new(),
    };
    let result = up_on_with(
        &mut fake,
        &smix_lease::store::LeaseDir::at(root.path().join("leases")),
        root.path(),
        "C8C-TEST-UDID",
        port,
        None,
        None,
        UpOptions::default(),
        RunnerTarget::Simulator,
    );
    let err = result.expect_err("no bundle is refused");
    assert!(matches!(err, UpError::NoApp), "{err}");
    assert!(err.to_string().contains("no --app passed"), "{err}");
    assert!(
        fake.attach_flags.is_empty(),
        "no bring-up was attempted: {:?}",
        fake.attach_flags
    );
}
