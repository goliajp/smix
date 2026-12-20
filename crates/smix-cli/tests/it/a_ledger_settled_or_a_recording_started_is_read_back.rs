//! `lease reconcile` and `record start`, with something there to settle
//! and something there to record.
//!
//! Both were only run on a device with no ledger, where reconcile says
//! `nothing to settle`. Here a ledger holds what an ended run left, and a
//! stand-in recorder really starts: the ledger read afterwards is what
//! the result reports. Every ledger is in a machine directory of the
//! test's own, every identifier is of a made-up shape, and the one
//! process started here ends by itself when its file appears.

use super::a_device_change_is_read_back::{Host, done, read_back};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};
use super::host_state_is_read_back::{a_process_that_has_ended, result_with};
use serde_json::{Value, json};
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn device() -> Value {
    json!({ "id": SIMULATOR, "kind": "simulator" })
}

/// A ledger for the simulator whose holder and runner process have both
/// ended, the runner on a port nothing listens on.
fn a_run_that_ended(host: &Host) -> (LeaseDir, PathBuf) {
    let leases = LeaseDir::at(host.machine.join("leases"));
    let ended = a_process_that_has_ended();
    let nobody = super::nobody_listens::nobody_listens();
    let port = nobody.port();
    smix_lease::store::add_resource(
        &leases,
        SIMULATOR,
        Resource::Runner {
            port,
            proc: ended.clone(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, SIMULATOR, ended).expect("name its holder");
    let file = host
        .machine
        .join("leases")
        .join(format!("{SIMULATOR}.json"));
    assert!(file.is_file(), "no ledger at {}", file.display());
    (leases, file)
}

/// The result of a reconcile that settled the ledger, which lists what it
/// kept.
fn reconciled(host: &Host) -> Value {
    let args = ["lease", "reconcile", "--device", SIMULATOR];
    result_with(host.command(&args), "lease reconcile", &["kept"])
}

/// What an ended run left is closed and the ledger judged again: free,
/// and gone from the machine directory.
#[test]
fn a_reconcile_judges_the_ledger_again_after_its_closes() {
    let host = Host::new("reconcile");
    host.xcrun(&simulator(&host));
    let (leases, file) = a_run_that_ended(&host);
    let said = reconciled(&host);
    assert_eq!(said["device"], device(), "{said}");
    read_back(&said, Ok(()));
    assert_eq!(
        said["after"],
        json!({ "ledger": "free", "owed": 0 }),
        "{said}"
    );
    assert_eq!(said["kept"], json!([]), "{said}");
    assert!(!file.exists(), "a settled ledger is still at {file:?}");
    assert!(
        smix_lease::store::read(&leases, SIMULATOR).is_ok_and(|ledger| ledger.is_none()),
        "the ledger still reads"
    );
}

/// A ledger that records only the boot, left by a holder that has ended,
/// is free and stays: the result lists the row it kept.
#[test]
fn a_ledger_of_only_a_boot_lists_the_boot_as_kept() {
    let host = Host::new("reconcile-boot-only");
    host.xcrun(&simulator(&host));
    let leases = LeaseDir::at(host.machine.join("leases"));
    smix_lease::store::record_boot(&leases, SIMULATOR, true).expect("record the boot");
    smix_lease::store::set_holder(&leases, SIMULATOR, a_process_that_has_ended())
        .expect("name its holder");
    let said = reconciled(&host);
    read_back(&said, Ok(()));
    assert_eq!(
        said["after"],
        json!({ "ledger": "free", "owed": 0 }),
        "{said}"
    );
    assert_eq!(
        said["kept"],
        json!([{
            "device": SIMULATOR, "kind": "booted", "pid": null, "port": null,
            "startedAtMs": null,
            "why": "a record of the device's state, not something to close",
        }]),
        "{said}"
    );
    assert!(
        smix_lease::store::read(&leases, SIMULATOR).is_ok_and(|ledger| ledger.is_some()),
        "the ledger of the boot is gone"
    );
}

/// The record of how a device's runner was built stands beside its
/// ledger: settling the ledger drops the two together. What an ended run
/// left here is a port forward, whose close does not touch that record,
/// so only dropping the ledger whole takes it away.
#[test]
fn a_settled_ledger_takes_the_record_of_its_runner_s_build_with_it() {
    use smix_capsule::runner::build_record;
    let host = Host::new("reconcile-build-record");
    host.xcrun(&simulator(&host));
    let leases = LeaseDir::at(host.machine.join("leases"));
    let ended = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        SIMULATOR,
        Resource::PortForward {
            local_port: 22195,
            device_port: 22195,
            proc: ended.clone(),
        },
    )
    .expect("record a port forward");
    smix_lease::store::set_holder(&leases, SIMULATOR, ended).expect("name its holder");
    let file = host
        .machine
        .join("leases")
        .join(format!("{SIMULATOR}.json"));
    assert!(file.is_file(), "no ledger at {}", file.display());
    let signed = build_record::Signed {
        team: "ZZTEAM0001".into(),
        bundle_prefix: None,
    };
    build_record::write(&leases, SIMULATOR, Some(&signed)).expect("a build record");
    let record = build_record::path(&leases, SIMULATOR).expect("where the record is kept");
    assert!(record.is_file(), "no build record at {}", record.display());
    let said = reconciled(&host);
    read_back(&said, Ok(()));
    assert!(!file.exists(), "a settled ledger is still at {file:?}");
    assert!(
        !record.exists(),
        "the ledger was settled and the record of its runner's build is still at {record:?}"
    );
}

/// A row a newer smix wrote keeps the ledger from being settled though
/// its holder has ended. The result says nothing was settled, and does
/// not call a process that has ended alive.
#[test]
fn a_ledger_kept_for_an_unread_row_does_not_call_its_ended_holder_alive() {
    let host = Host::new("reconcile-unread-row");
    host.xcrun(&simulator(&host));
    let (leases, file) = a_run_that_ended(&host);
    let mut ledger: Value =
        serde_json::from_slice(&std::fs::read(&file).expect("the ledger")).expect("a ledger");
    ledger["resources"]
        .as_array_mut()
        .expect("a ledger's rows")
        .push(json!({ "kind": "somethingFromTheFuture", "port": 9 }));
    std::fs::write(&file, ledger.to_string()).expect("the temp dir is writable");
    let said = done(&host, &["lease", "reconcile", "--device", SIMULATOR]);
    assert_eq!(said["device"], device(), "{said}");
    read_back(&said, Err("nothing was settled"));
    assert_eq!(
        said["after"],
        json!({ "ledger": "held", "owed": 0 }),
        "{said}"
    );
    let kept = smix_lease::store::read(&leases, SIMULATOR)
        .expect("the ledger reads")
        .expect("a ledger with a row nobody could read was dropped");
    assert_eq!(
        smix_lease::unnamed_kinds(&kept),
        ["somethingFromTheFuture"],
        "the row that could not be read is not in the ledger kept"
    );
    assert_eq!(kept.resources.len(), 2, "{kept:?}");
    let why = said["why"].as_str().expect("a reason");
    assert!(
        !why.contains("is alive"),
        "the holder ended before the command ran, and the reason calls it alive: {why}"
    );
}

/// Ends the stand-in recorder, which leaves once this file is there.
struct Stop(String);

impl Drop for Stop {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.0, b"");
    }
}

/// A recording that started is read from the ledger: its recorder is
/// running and writes to the file asked for, and the recorder is the
/// device's holder from then on.
#[test]
fn a_started_recording_is_read_back_from_the_ledger() {
    let host = Host::new("record-start");
    let stop = Stop(host.at("stop"));
    // the simulator is on: one that is off has no screen to record
    std::fs::write(host.at("on"), b"").expect("the temp dir is writable");
    host.xcrun(&format!(
        "simctl\\ io*recordVideo*) exec perl -e \
         'alarm 120; until (-e $ARGV[0]) {{ select(undef, undef, undef, 0.05) }}' '{}';;\n{}",
        stop.0,
        simulator(&host)
    ));
    let output = host.at("run.mp4");
    let said = done(
        &host,
        &[
            "record", "start", "--device", SIMULATOR, "--output", &output,
        ],
    );
    assert_eq!(said["device"], device(), "{said}");
    read_back(&said, Ok(()));
    let pid = said["after"]["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok())
        .unwrap_or_else(|| panic!("the result names no recorder: {said}"));
    assert_eq!(
        said["after"],
        json!({ "recording": true, "output": output, "pid": pid }),
        "{said}"
    );
    let asked = host.asked_xcrun();
    let started = format!("simctl io {SIMULATOR} recordVideo {output}");
    assert_eq!(
        asked.iter().filter(|l| **l == started).count(),
        1,
        "{asked:?}"
    );

    let leases = LeaseDir::at(host.machine.join("leases"));
    let ledger = smix_lease::store::read(&leases, SIMULATOR)
        .expect("the ledger reads")
        .expect("a recording leaves a ledger");
    let rows: Vec<(&str, u32)> = ledger
        .known_resources()
        .filter_map(|r| match r {
            Resource::Recording { path, proc } => Some((path.as_str(), proc.pid)),
            _ => None,
        })
        .collect();
    assert_eq!(rows, [(output.as_str(), pid)]);
    assert_eq!(
        ledger.holder.pid, pid,
        "the recorder is not the device's holder: {}",
        ledger.holder.cmd
    );
    let recorder = smix_lease::holder::identify_checked(pid)
        .expect("the table answers")
        .unwrap_or_else(|| panic!("the result names pid {pid}, which is not running"));
    assert!(
        recorder.cmd.contains(&stop.0),
        "pid {pid} is not the stand-in recorder: {}",
        recorder.cmd
    );

    // an independent read: `record status` asks the ledger and the table
    let out = host.run(&["record", "status", "--device", SIMULATOR, "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let status = object(&out, "smix record status --json");
    assert_eq!(status["recording"], true, "{status}");
    assert_eq!(status["output"], output.as_str(), "{status}");

    drop(stop);
    let asked_to_end = Instant::now();
    while smix_lease::holder::identify_checked(pid)
        .expect("the table answers")
        .is_some_and(|live| live.started_at == recorder.started_at)
    {
        assert!(
            asked_to_end.elapsed() < Duration::from_secs(10),
            "the stand-in recorder (pid {pid}) did not end"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
