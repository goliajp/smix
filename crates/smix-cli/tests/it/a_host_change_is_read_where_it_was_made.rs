//! What a host command reads after it acted is the thing it acted on.
//!
//! `runner down` called a port closed when a connection to it was taken
//! and nothing came back, `record stop` looked only for the ledger row it
//! had just deleted, and `cleanup --orphans` counted nothing left on a
//! machine whose device lists it could not read. Each of these is driven
//! here with something really there: a listener this test binds, a
//! process this test starts, a ledger this test writes into a machine
//! directory of its own. Every identifier is of a made-up shape.

use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, executable, host_tools};
use super::host_state_is_read_back::{
    a_process_that_has_ended, a_workspace, result, result_with, verified,
};
use super::plain_runner::{Answer, runner};
use serde_json::{Value, json};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STOPPED: &str = "0D0D0D0D-1111-2222-3333-666666666666";
const SILENT: &str = "0D0D0D0D-1111-2222-3333-777777777777";
const IDLE: &str = "0D0D0D0D-1111-2222-3333-888888888888";
const ON_A_PORT: &str = "0D0D0D0D-1111-2222-3333-999999999999";

/// A ledger for `id` whose runner row names `port` and whose holder and
/// runner process have both ended.
fn a_runner_left_recorded(m: &Path, id: &str, port: u16) {
    let leases = LeaseDir::at(m.join("leases"));
    let ended = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        id,
        Resource::Runner {
            port,
            proc: ended.clone(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, id, ended).expect("name its holder");
}

fn runner_down(m: &Path, port: u16) -> Value {
    let port = port.to_string();
    let mut c = smix(m, &["runner", "down", "--runner-port", &port]);
    c.env("HOME", m).current_dir(m);
    result_with(c, "runner down", &[])
}

/// A recorded runner whose port refuses a connection is down. One whose
/// port takes the connection and says nothing is not known to be.
#[test]
fn a_port_that_takes_a_connection_and_says_nothing_is_not_called_closed() {
    let (m, free) = a_workspace("host-port-after-down");
    a_runner_left_recorded(&m, STOPPED, free.port());
    let said = runner_down(&m, free.port());
    verified(&said);
    assert_eq!(
        said["device"],
        json!({ "id": STOPPED, "kind": "simulator" }),
        "{said}"
    );
    assert_eq!(
        said["after"],
        json!({ "port": free, "recorded": false, "answers": false, "forward": null }),
        "{said}"
    );

    // bound and never read from: a connection is taken and nothing answers
    let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    let port = silent.local_addr().expect("addr").port();
    a_runner_left_recorded(&m, SILENT, port);
    let said = runner_down(&m, port);
    assert_eq!(
        said["verified"], false,
        "a listener is still on port {port}: {said}"
    );
    let why = said["why"].as_str().expect("a reason");
    assert!(
        why.contains(&format!("port {port}")) && why.contains("could not be told"),
        "the reason does not say what the port did: {why}"
    );
    assert_eq!(
        said["after"],
        json!({ "port": port, "recorded": false, "answers": null, "forward": null }),
        "{said}"
    );
    drop(silent);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A process this test started that sleeps until it is interrupted,
/// reaped as soon as it ends so that its pid leaves the process table,
/// and what the table says it is. It takes SIGINT the default way
/// whatever this test inherited: a job started in the background by a
/// shell without job control ignores it, and so would a plain `sleep`.
fn a_recorder() -> (Arc<Mutex<Child>>, ProcIdentity) {
    a_process_that_on_sigint("DEFAULT")
}

/// The same, with SIGINT handled as `disposition` says.
fn a_process_that_on_sigint(disposition: &str) -> (Arc<Mutex<Child>>, ProcIdentity) {
    let mut child = Command::new("perl")
        .args([
            "-e",
            &format!("$SIG{{INT}} = '{disposition}'; $| = 1; print \"set\\n\"; sleep 600"),
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn perl");
    let pid = child.id();
    // it says so once the signal is set: one sent before that meets
    // whatever this test inherited, which in a background job is "ignore"
    let mut said = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().expect("piped")),
        &mut said,
    )
    .expect("read the recorder's line");
    assert_eq!(said, "set\n", "the recorder did not start");
    // between fork and exec the child's command line is still this test's
    let started = Instant::now();
    let identity = loop {
        let id = smix_lease::holder::identify_checked(pid)
            .expect("the table answers")
            .expect("identify the recorder");
        if id.cmd.contains("sleep") || started.elapsed() > Duration::from_secs(5) {
            break id;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let child = Arc::new(Mutex::new(child));
    let reaped = Arc::clone(&child);
    super::plain_runner::stand_in::beside(move |ending| {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(120) {
            if reaped
                .lock()
                .expect("the recorder")
                .try_wait()
                .expect("poll")
                .is_some()
            {
                return;
            }
            if ending.comes_within(Duration::from_millis(20)) {
                return;
            }
        }
    });
    (child, identity)
}

/// The top-level boxes of a movie a player opens.
fn a_finished_movie(path: &Path) {
    let mut bytes = Vec::new();
    for (kind, body) in [(b"ftyp", 12usize), (b"mdat", 64), (b"moov", 40)] {
        bytes.extend_from_slice(&u32::try_from(8 + body).expect("small").to_be_bytes());
        bytes.extend_from_slice(kind);
        bytes.extend(std::iter::repeat_n(0u8, body));
    }
    std::fs::write(path, bytes).expect("the temp dir is writable");
}

/// The recorder the ledger named is asked for again once it was stopped:
/// a row deleted from the ledger says nothing of the process it named.
#[test]
fn record_stop_asks_whether_the_recorder_it_stopped_still_runs() {
    let m = machine("host-record-stop");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    let movie = m.join("run.mp4");
    a_finished_movie(&movie);
    let (recorder, identity) = a_recorder();
    let leases = LeaseDir::at(m.join("leases"));
    smix_lease::store::add_resource(
        &leases,
        EMULATOR,
        Resource::Recording {
            path: movie.display().to_string(),
            proc: identity.clone(),
        },
    )
    .expect("record the recording");
    smix_lease::store::set_holder(&leases, EMULATOR, identity.clone()).expect("name its holder");

    let mut c = smix(&m, &["record", "stop", "--device", EMULATOR]);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", &m)
        .current_dir(bin.path());
    let out = c.arg("--json").output().expect("smix runs");
    let ended = {
        let mut child = recorder.lock().expect("the recorder");
        let ended = child.try_wait().expect("poll the recorder").is_some();
        if !ended {
            child.kill().expect("end the recorder this test started");
            child.wait().expect("reap");
        }
        ended
    };
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        super::a_scope_is_taken_in_turn::text(&out)
    );
    let said = super::a_json_answer_is_one_object::object(&out, "smix record stop --json");
    assert!(
        ended,
        "the recorder (pid {}) outlived the stop",
        identity.pid
    );
    verified(&said);
    assert_eq!(
        said["after"],
        json!({ "recording": false, "pid": identity.pid, "running": false }),
        "the result does not say what the recorder's pid was found to be: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// A recorder that would not stop is said in the error itself: with
/// `--json` the lines a person reads above the error are not printed.
#[test]
fn a_recorder_that_would_not_stop_is_named_in_the_error() {
    let m = machine("host-record-stop-ignored");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    let movie = m.join("run.mp4");
    a_finished_movie(&movie);
    let (recorder, identity) = a_process_that_on_sigint("IGNORE");
    let leases = LeaseDir::at(m.join("leases"));
    smix_lease::store::add_resource(
        &leases,
        EMULATOR,
        Resource::Recording {
            path: movie.display().to_string(),
            proc: identity.clone(),
        },
    )
    .expect("record the recording");
    smix_lease::store::set_holder(&leases, EMULATOR, identity.clone()).expect("name its holder");

    let mut c = smix(&m, &["record", "stop", "--device", EMULATOR]);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env("HOME", &m)
        .current_dir(bin.path());
    let out = c.arg("--json").output().expect("smix runs");
    {
        let mut child = recorder.lock().expect("the recorder");
        child.kill().expect("end the recorder this test started");
        child.wait().expect("reap");
    }
    let said = super::a_scope_is_taken_in_turn::text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let reason = format!("recording pid {} ignored SIGINT", identity.pid);
    assert!(
        said.contains(&reason),
        "the error does not say why the stop was not clean: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

fn scope_file(m: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(m.join("scopes").join("s.json")).expect("the scope"))
        .expect("a scope's file")
}

/// A renewal writes a time and, when asked, a label: both are what the
/// result reports from the scope's file, and both moved.
#[test]
fn a_renewal_is_read_back_by_the_time_and_the_label_it_wrote() {
    let m = machine("host-renew");
    verified(&result(&m, "lease scope", &["s", "--device", EMULATOR]));
    verified(&result(
        &m,
        "lease acquire",
        &["--scope", "s", "--holder", "a"],
    ));
    let before = scope_file(&m);
    assert!(before["holder"]["until"].is_null(), "{before}");

    let renewed = result(
        &m,
        "lease renew",
        &["--scope", "s", "--holder", "a", "--until", "+30m tests"],
    );
    verified(&renewed);
    let file = scope_file(&m);
    let seen = file["holder"]["lastSeen"].as_str().expect("a time");
    let until = file["holder"]["until"].as_str().expect("a label");
    assert_ne!(
        file["holder"]["lastSeen"], before["holder"]["lastSeen"],
        "{file}"
    );
    assert!(until.contains("tests"), "{until}");
    assert_eq!(renewed["after"]["lastSeen"], seen, "{renewed}");
    assert_eq!(renewed["after"]["until"], until, "{renewed}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A device smix booted, left idle by a holder that ended, and another a
/// killed run left a setting changed on, on a machine whose simulators
/// cannot be listed: whether either still runs was not read, so the
/// cleanup fails naming each and the list, and takes nothing for done.
#[test]
fn a_device_list_that_could_not_be_read_is_not_a_machine_with_nothing_left() {
    let m = machine("host-orphans");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (_, sdk) = host_tools(bin.path());
    executable(
        &bin.path().join("xcrun"),
        "#!/bin/sh\necho 'simctl: the device list is not available' >&2\nexit 1\n",
    );
    let path = format!(
        "{}:{}",
        bin.path().display(),
        super::xcrun_stand_in::host_path()
    );
    let leases = LeaseDir::at(m.join("leases"));
    smix_lease::store::add_resource(&leases, IDLE, Resource::Booted { by_us: true })
        .expect("record the boot");
    smix_lease::store::set_holder(&leases, IDLE, a_process_that_has_ended())
        .expect("name its holder");
    let change = smix_lease::environment::EnvChange {
        setting: "appearance".into(),
        before: "light".into(),
        app: None,
    };
    smix_lease::environment::record(&leases, STOPPED, change).expect("record the setting");
    smix_lease::store::set_holder(&leases, STOPPED, a_process_that_has_ended())
        .expect("name its holder");
    // idle for longer than the one second the command is given below
    std::thread::sleep(Duration::from_millis(2100));

    let mut c = smix(&m, &["cleanup", "--orphans", "--json"]);
    c.env("PATH", &path)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env("SMIX_IDLE_DEVICE_SECS", "1")
        .env("HOME", &m)
        .current_dir(bin.path());
    let out = c.output().expect("smix runs");
    let said = text(&out);
    assert_eq!(
        out.status.code(),
        Some(1),
        "simctl listed nothing, and the devices were taken as not running: {said}"
    );
    let mut walked = 0;
    for (id, what) in [(IDLE, "could not reclaim"), (STOPPED, "could not put back")] {
        let named = format!("{what} {id}");
        let line = said.lines().find(|line| line.starts_with(&named));
        let line = line.unwrap_or_else(|| panic!("no line starts `{named}`: {said}"));
        assert!(
            line.contains("simctl could not list the simulators"),
            "the list that was not read is not named: {line}"
        );
        assert!(
            smix_lease::store::read(&leases, id).is_ok_and(|ledger| ledger.is_some()),
            "{id}'s ledger was dropped though nothing was read of it"
        );
        walked += 1;
    }
    assert_eq!(walked, 2);
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command given only a port acts on a device all the same: when this
/// machine's ledger names the device whose runner is on that port, the
/// result names it, and otherwise it names none.
#[test]
fn a_command_given_only_a_port_names_the_device_the_ledger_has_on_it() {
    let m = machine("host-port-only");
    let tree = || {
        Answer::new(
            "200 OK",
            json!({
                "rawType": "application", "enabled": true, "selected": false,
                "hasFocus": false, "visible": true,
                "bounds": {"x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0}, "children": []
            })
            .to_string(),
        )
    };
    let capture = |port: u16| {
        let out = m.join(format!("tree-{port}.json"));
        let port = port.to_string();
        let c = smix(
            &m,
            &[
                "authoring",
                "capture-tree",
                out.to_str().expect("utf-8"),
                "--runner-port",
                &port,
            ],
        );
        let said = result_with(c, "authoring capture-tree", &[]);
        assert!(out.exists(), "no tree was written to {}", out.display());
        said
    };

    let (unrecorded, _) = runner(&[("/tree", tree())], tree());
    let said = capture(unrecorded);
    assert!(said["device"].is_null(), "{said}");

    let (recorded, _) = runner(&[("/tree", tree())], tree());
    a_runner_left_recorded(&m, ON_A_PORT, recorded);
    let said = capture(recorded);
    assert_eq!(
        said["device"],
        json!({ "id": ON_A_PORT, "kind": "simulator" }),
        "the ledger records {ON_A_PORT}'s runner on port {recorded}: {said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// A stand-in `adb` that knows one running emulator, takes every write,
/// and answers `pidof` with `pidof`: a line of shell.
pub(super) fn adb_answering_pidof(dir: &Path, pidof: &str) -> (String, std::path::PathBuf) {
    let sdk = dir.join("sdk");
    let tools = sdk.join("platform-tools");
    std::fs::create_dir_all(&tools).expect("the temp dir is writable");
    executable(
        &tools.join("adb"),
        &format!(
            "#!/bin/sh\n\
             case \"$*\" in\n\
             devices*) echo 'List of devices attached'; echo '{EMULATOR}\tdevice'; exit 0;;\n\
             *pidof*) {pidof};;\n\
             *) exit 0;;\n\
             esac\n"
        ),
    );
    let path = format!("{}:{}", tools.display(), super::xcrun_stand_in::host_path());
    (path, sdk)
}

/// An Android runner is a process on the device. A forward that was
/// removed makes the host's port refuse whether or not that process
/// still runs, so the device is asked for the process itself.
#[test]
fn an_android_runner_is_down_when_its_process_has_left_the_device() {
    use super::a_device_change_is_read_back::OFFLINE;
    use super::a_read_back_says_how_long_it_looked::Looked::{ByVerb, FailedRead};
    let gone = "whether the runner's process still runs on emulator-5998 could not be read: \
                adb shell pidof dev.smix.runner.test exited 1: error: device offline\n";
    let cases = [
        ("exit 1", Some(false), None, ByVerb),
        ("echo 4242", Some(true), Some("is still running"), ByVerb),
        (OFFLINE, None, Some("could not be read"), FailedRead(gone)),
    ];
    let mut read = 0;
    for (pidof, running, why, looked) in cases {
        let (m, port) = a_workspace("host-android-down");
        let (path, sdk) = adb_answering_pidof(&m, pidof);
        let leases = LeaseDir::at(m.join("leases"));
        let ended = a_process_that_has_ended();
        smix_lease::store::add_resource(
            &leases,
            EMULATOR,
            Resource::AndroidRunner {
                port: port.port(),
                serial: EMULATOR.into(),
                proc: ended.clone(),
                bundle: None,
            },
        )
        .expect("record a runner");
        smix_lease::store::set_holder(&leases, EMULATOR, ended).expect("name its holder");

        let mut c = smix(&m, &["runner", "down", "--device", EMULATOR]);
        c.env("PATH", &path)
            .env("ANDROID_HOME", &sdk)
            .env_remove("ANDROID_SDK_ROOT")
            .env("HOME", &m)
            .current_dir(&m);
        let said = super::read_back_results::result_with_as(c, "runner down", &[], looked);
        assert_eq!(
            said["device"],
            json!({ "id": EMULATOR, "kind": "emulator" }),
            "{said}"
        );
        assert_eq!(
            said["after"],
            json!({ "port": port, "recorded": false, "answers": false, "running": running }),
            "`pidof` answered `{pidof}`: {said}"
        );
        match why {
            None => verified(&said),
            Some(part) => {
                assert_eq!(
                    said["verified"], false,
                    "`pidof` answered `{pidof}`: {said}"
                );
                assert!(
                    said["why"].as_str().is_some_and(|w| w.contains(part)),
                    "the reason does not say `{part}`: {said}"
                );
            }
        }
        read += 1;
        std::fs::remove_dir_all(&m).unwrap();
    }
    assert_eq!(read, 3);
}
