//! What a bring-up that ends without a runner takes out of the ledger: the
//! row and the build record of the process it started, and no others that
//! were written over them meanwhile.
//!
//! The bring-up is the real one, of a made-up phone, in a process of its
//! own with stand-ins for the tools it starts. The stand-in `xcodebuild`
//! puts another bring-up's files in place once its own row is there.

use super::standins::{CASE, Started, WAITS, bring_up_in, executable, gone_within, pids_in, rows};
use smix_capsule::runner::{
    BringUpForwardingThrough, RunnerTarget, UpOptions, build_record, machine_leases, up_on_with,
};
use smix_lease::store::{LeaseDir, add_resource, identify_self, read};
use smix_lease::{ProcIdentity, Resource};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PHONE: &str = "00008999-000A11C0FFEE008E";

/// How the bring-up ends: the case, what `xcodebuild` does once it is
/// recorded, what `/health` says, and what is said of it.
const ENDS: [[&str; 4]; 4] = [
    ["exited", "exit 65", "", "xcodebuild exited early"],
    [
        "timed-out",
        "exec sleep 300",
        "",
        "did not become usable within 2s",
    ],
    [
        "another-version",
        "exec sleep 300",
        r#"{"ok":true,"runnerVersion":"0.0.1"}"#,
        "0.0.1",
    ],
    [
        "no-common-wire",
        "exec sleep 300",
        r#"{"ok":true,"wireSchema":{"supports":[9999]}}"#,
        "9999",
    ],
];

/// The bring-up itself, in the process `bring_up_in` started. The port is
/// answered once the forwarder runs, as a runner once `xcodebuild` is done
/// with the ledger.
fn the_bring_up() {
    let case = std::env::var(CASE).expect("the case");
    let [_, _, health, _] = ENDS.into_iter().find(|e| e[0] == case).expect("a case");
    let root = std::env::current_dir().expect("cwd");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let at = root.clone();
    std::thread::spawn(move || {
        while !at.join("forwarder.pids").exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).expect("bind again");
        serve(&listener, health, &at.join("written"));
    });
    let ended = up_on_with(
        &mut BringUpForwardingThrough(&root.join("forwarder")),
        &machine_leases().expect("a machine directory"),
        &root,
        PHONE,
        port,
        Some("dev.fixture"),
        Some(&root.join("Runner.xcodeproj")),
        UpOptions::default(),
        RunnerTarget::Physical {
            team: "ZZTEAM0001",
            bundle_prefix: None,
        },
    );
    println!("bring-up ended: {}", ended.expect_err("no runner comes up"));
}

fn serve(listener: &std::net::TcpListener, health: &str, from: &Path) {
    use std::io::{Read, Write};
    for mut sock in listener.incoming().flatten() {
        // a connection that asks nothing is the wait for the forwarder
        if sock.read(&mut [0u8; 2048]).unwrap_or(0) == 0 {
            continue;
        }
        let status = if !health.is_empty() && from.exists() {
            200
        } else {
            503
        };
        let _ = write!(
            sock,
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{health}",
            health.len()
        );
    }
}

/// The ledger of `PHONE` and the record of its build under `machine`.
fn files(machine: &Path) -> [PathBuf; 2] {
    let name = format!("{PHONE}.json");
    ["leases", "runner-builds"].map(|dir| machine.join(dir).join(&name))
}

/// Run the case, with the files of `theirs` put in place of its own when
/// there is one.
fn ended(test: &str, [case, then, _, says]: [&str; 4], theirs: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    std::fs::create_dir(root.join("Runner.xcodeproj")).expect("a project to name");
    executable(&root.join("forwarder"), WAITS);
    let [ledger, build] = files(root);
    let mut put = String::new();
    if theirs {
        another_s(&root.join("theirs"));
        for (from, to) in files(&root.join("theirs")).iter().zip([&ledger, &build]) {
            let (from, to) = (from.display(), to.display());
            put += &format!("cp '{from}' '{to}.new' && mv '{to}.new' '{to}'\n");
        }
    }
    let ledger = ledger.display();
    executable(
        &root.join("xcodebuild"),
        &format!(
            // an interrupt that comes before the files are in place ends it after
            "trap early=1 INT\necho $$ >> \"$0.pids\"\ni=0\n\
             until grep -q '\"kind\": *\"runner\"' '{ledger}' || [ $i -ge 200 ]; do\n\
             sleep 0.05; i=$((i+1))\ndone\n{put}: > \"$(dirname \"$0\")/written\"\n\
             trap 'exit 0' INT\n[ -z \"$early\" ] || exit 0\n{then}"
        ),
    );
    let started = Started {
        pid_files: vec![root.join("forwarder.pids"), root.join("xcodebuild.pids")],
        children: Vec::new(),
    };
    let secs = if case == "timed-out" { "2" } else { "20" };
    let name = format!("a_failed_bring_up_drops_its_own_row::{test}");
    let said = bring_up_in(root, &name, case, &[("SMIX_RUNNER_UP_TIMEOUT_SECS", secs)]);
    assert!(
        said.contains(says),
        "{case} did not end as it should:\n{said}"
    );
    for pid in started.pid_files.iter().flat_map(|f| pids_in(f)) {
        assert!(gone_within(pid, Duration::from_secs(10)), "{case}: {pid}");
    }
    dir
}

/// Write what another bring-up of `PHONE` records under `machine`.
fn another_s(machine: &Path) {
    let leases = LeaseDir::at(machine.join("leases"));
    let proc = identify_self();
    for row in [
        Resource::PortForward {
            local_port: 22195,
            device_port: 22195,
            proc: proc.clone(),
        },
        Resource::Runner {
            port: 22195,
            proc: proc.clone(),
            bundle: None,
            log: None,
        },
    ] {
        add_resource(&leases, PHONE, row).expect("their row");
    }
    let signed = build_record::Signed {
        team: "ZZTEAM0002".into(),
        bundle_prefix: None,
    };
    build_record::write_for(&leases, PHONE, &signed, &proc).expect("their build");
}

fn build_in(machine: &Path) -> Option<(build_record::Signed, Option<build_record::BuiltFor>)> {
    build_record::read_with_its_runner(&LeaseDir::at(machine.join("leases")), PHONE)
        .expect("the build record reads")
}

// red when the runner row is dropped by its kind
#[test]
fn another_runner_s_row_and_build_record_outlive_a_bring_up_that_failed() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    for end in ENDS {
        let dir = ended(
            "another_runner_s_row_and_build_record_outlive_a_bring_up_that_failed",
            end,
            true,
        );
        let [now, theirs] = [dir.path().into(), dir.path().join("theirs")].map(|m: PathBuf| {
            let lease = read(&LeaseDir::at(m.join("leases")), PHONE).expect("the ledger reads");
            (lease.map(|l| l.resources), build_in(&m))
        });
        assert!(theirs.0.is_some() && theirs.1.is_some(), "{theirs:?}");
        assert_eq!(now, theirs, "{}", end[0]);
        let me: ProcIdentity = identify_self();
        assert!(theirs.1.and_then(|(_, of)| of).is_some_and(|of| of.is(&me)));
    }
}

#[test]
fn a_bring_up_that_failed_takes_its_own_row_and_build_record_with_it() {
    if std::env::var(CASE).is_ok() {
        return the_bring_up();
    }
    for end in ENDS {
        let dir = ended(
            "a_bring_up_that_failed_takes_its_own_row_and_build_record_with_it",
            end,
            false,
        );
        assert_eq!(rows(dir.path(), PHONE, |_| true), 0, "{}", end[0]);
        assert_eq!(build_in(dir.path()), None, "{}", end[0]);
    }
}
