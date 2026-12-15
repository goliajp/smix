//! `smix down` where it has something to stop: a ledger an ended run
//! left, a web demo process its pattern matches, and a residue that
//! survives the sweep.
//!
//! `down` matches host processes by command text across the whole
//! machine, with `pkill` and `pgrep` looked up on `PATH`. Here `PATH`
//! holds only this test's directory of stand-ins, so a step whose
//! stand-in is missing fails to start a tool rather than reaching the
//! machine's own: every `pkill` and `pgrep` that runs is a script that
//! writes its arguments down and signals nothing. The ledger is in a
//! machine directory of the test's own, the runner port is one nobody
//! listens on, and no device is registered.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{smix, text};
use super::every_command_answers_in_json::executable;
use super::host_state_is_read_back::{a_process_that_has_ended, a_workspace};
use serde_json::json;
use smix_lease::Resource;
use smix_lease::store::LeaseDir;
use std::path::Path;
use std::process::Output;

const PROTECTED: &str = "0E0E0E0E-1111-2222-3333-444444444444";
const LEFT: &str = "0B0B0B0B-1111-2222-3333-444444444444";
const STEP_3: [&str; 2] = [
    "pkill -TERM -f smix/web/node_modules/.bin/vite",
    "pkill -TERM -f smix-demo-target/debug/smix-server",
];
const RESIDUE: &str = "pgrep -fl xcodebuild.*Smix|smix-server|smix/web.*vite";

/// The stand-ins: `pkill` matches the web demo's vite only, `pgrep`
/// prints `residue` for the residue pattern. Every other tool is absent.
fn stand_ins(dir: &Path, residue: &str) -> std::path::PathBuf {
    let bin = dir.join("process-table");
    std::fs::create_dir(&bin).expect("the temp dir is writable");
    let log = dir.join("asked.log");
    for (tool, answer) in [
        (
            "pkill",
            "case \"$*\" in *vite*) exit 0 ;; *) exit 1 ;; esac".to_string(),
        ),
        (
            "pgrep",
            format!("[ -n '{residue}' ] && echo '{residue}' && exit 0; exit 1"),
        ),
    ] {
        executable(
            &bin.join(tool),
            &format!(
                "#!/bin/sh\necho \"{tool} $*\" >> '{}'\n{answer}\n",
                log.display()
            ),
        );
    }
    bin
}

/// `smix down --json` with `PATH` set to the stand-ins alone, after a
/// ledger for an ended run is written beside the record of its runner's
/// build. The tools' lines and the output; the ledger and the record are
/// read afterwards. A replacement may have written its signing before
/// writing its runner row.
///
/// What the ended run left is a port forward on a port of its own, not
/// the runner port: closing it does not touch the build record, and the
/// runner step does not reach it, so only the sweep dropping the settled
/// ledger whole takes the record away.
fn down(tag: &str, residue: &str, replacement_build: bool) -> (Vec<String>, Output) {
    use smix_capsule::runner::build_record;
    let (m, nobody) = a_workspace(tag);
    let forwarded = super::nobody_listens::nobody_listens();
    let leases = LeaseDir::at(m.join("leases"));
    let ended = a_process_that_has_ended();
    smix_lease::store::add_resource(
        &leases,
        LEFT,
        Resource::PortForward {
            local_port: forwarded.port(),
            device_port: forwarded.port(),
            proc: ended.clone(),
        },
    )
    .expect("record a port forward");
    smix_lease::store::set_holder(&leases, LEFT, ended).expect("name its holder");
    let signed = build_record::Signed {
        team: "ZZTEAM0002".into(),
        bundle_prefix: None,
    };
    if replacement_build {
        build_record::write_for(&leases, LEFT, &signed, &smix_lease::store::identify_self())
            .expect("a build record for a runner not yet listed in the ledger");
    } else {
        build_record::write(&leases, LEFT, Some(&signed)).expect("a legacy build record");
    }
    let record = build_record::path(&leases, LEFT).expect("where the record is kept");
    assert!(record.is_file(), "no build record at {}", record.display());
    let bin = stand_ins(&m, residue);
    let out = smix(&m, &["down", "--runner-port", &nobody, "--json"])
        .env("PATH", &bin)
        .env("HOME", &*m)
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_SIMS_JSON")
        .env_remove("SMIX_WORKSPACE")
        .current_dir(&*m)
        .output()
        .expect("smix runs");
    let asked = std::fs::read_to_string(m.join("asked.log")).unwrap_or_default();
    let left = smix_lease::store::read(&leases, LEFT).expect("the ledger reads");
    assert!(
        left.is_none(),
        "the ended run's ledger was not settled: {left:?}\n{}",
        text(&out)
    );
    assert_eq!(
        record.exists(),
        replacement_build,
        "unexpected build record at {record:?}"
    );
    (asked.lines().map(str::to_string).collect(), out)
}

/// What was settled, signalled and looked for, in that order, and a
/// result that read the ledgers again.
#[test]
fn down_settles_the_ledger_stops_the_demo_and_finds_nothing_left() {
    let (asked, out) = down("down-something", "", false);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let pkills: Vec<&str> = asked
        .iter()
        .filter(|l| l.starts_with("pkill"))
        .map(String::as_str)
        .collect();
    assert_eq!(pkills, STEP_3, "{asked:?}");
    let residue: Vec<&str> = asked
        .iter()
        .filter(|l| l.starts_with("pgrep -fl"))
        .map(String::as_str)
        .collect();
    assert_eq!(residue, [RESIDUE], "{asked:?}");
    let said = object(&out, "smix down --json");
    assert_eq!(said["verb"], "down", "{said}");
    assert_eq!(said["ok"], true, "{said}");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(
        said["after"],
        json!({ "ledgers": [], "held": [] }),
        "{said}"
    );
}

#[test]
fn down_keeps_signing_written_before_a_replacement_runner_is_recorded() {
    let (_, out) = down("down-keeps-replacement-signing", "", true);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

/// A process the residue pattern still finds, on no device, is this
/// sweep's to answer for: `down` fails and names it.
#[test]
fn down_fails_and_names_a_process_its_sweep_left_running() {
    let line = "4242 /x/smix-demo-target/debug/smix-server";
    let (asked, out) = down("down-residue", line, false);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert_eq!(
        asked.iter().filter(|l| l.starts_with("pkill")).count(),
        STEP_3.len(),
        "{asked:?}"
    );
    let said = object(&out, "smix down --json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["cause"], "host", "{said}");
    let message = said["message"].as_str().unwrap_or_default();
    for part in ["smix down left 1 thing(s)", "STILL RUNNING", line] {
        assert!(message.contains(part), "{part:?} missing from: {said}");
    }
}

fn record_booted_sim(leases: &LeaseDir, machine: &Path, udid: &str, alias: &str) {
    use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};
    SimRegistry::register(
        &machine.join("devices"),
        alias,
        RegisteredSim {
            udid: udid.into(),
            device_name: alias.into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
            kind: DeviceKind::Simulator,
            destructive_opt_in: Default::default(),
        },
    )
    .expect("register in the disposable machine");
    smix_lease::store::add_resource(leases, udid, Resource::Booted { by_us: true })
        .expect("record the boot");
    smix_lease::store::set_holder(leases, udid, a_process_that_has_ended())
        .expect("record the former holder");
}

fn simctl_stand_in(bin: &Path, machine: &Path) {
    let inventory = json!({
        "devices": {
            "fake.runtime": [{
                "name": "Scoped",
                "udid": PROTECTED,
                "state": "Booted",
                "isAvailable": true
            }]
        }
    });
    executable(
        &bin.join("xcrun"),
        &format!(
            r#"#!/bin/sh
printf '%s\n' "xcrun $*" >> '{}'
case "$2" in
list) printf '%s\n' '{}' ;;
shutdown) exit 0 ;;
*) exit 64 ;;
esac
"#,
            machine.join("asked.log").display(),
            inventory
        ),
    );
}

#[test]
fn down_keeps_the_scoped_runner_on_its_requested_port_and_settles_other_devices() {
    use super::host_state_is_read_back::result;

    let (m, port) = a_workspace("down-scoped-runner");
    let leases = LeaseDir::at(m.join("leases"));
    record_booted_sim(&leases, &m, LEFT, "unscoped");
    record_booted_sim(&leases, &m, PROTECTED, "scoped");
    smix_lease::store::add_resource(
        &leases,
        PROTECTED,
        Resource::Runner {
            port: port.port(),
            proc: a_process_that_has_ended(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner on the requested port");
    result(&m, "lease scope", &["scope-for-down", "--device", "scoped"]);
    let acquired = result(
        &m,
        "lease acquire",
        &["--scope", "scope-for-down", "--holder", "scope-holder"],
    );
    assert_eq!(acquired["after"]["holder"], "scope-holder");

    let residue = format!("4242 xcodebuild test -project SmixRunner id={PROTECTED}");
    let bin = stand_ins(&m, &residue);
    executable(&bin.join("lsof"), "#!/bin/sh\nexit 1\n");
    simctl_stand_in(&bin, &m);
    let out = smix(&m, &["down", "--runner-port", &port, "--json"])
        .env("PATH", &bin)
        .env("HOME", &*m)
        .env("SMIX_LEASE_HOLDER", "scope-outsider")
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_SIMS_JSON")
        .env_remove("SMIX_WORKSPACE")
        .current_dir(&*m)
        .output()
        .expect("smix runs with stand-ins");

    let output = text(&out);
    assert_eq!(out.status.code(), Some(0), "{output}");
    assert!(
        output.contains(&format!("runner on port {port}, {PROTECTED}, left alone"))
            && output.contains("scope-holder"),
        "{output}"
    );
    let said = object(&out, "smix down --json");
    assert_eq!(said["verified"], true, "{said}");
    assert_eq!(said["after"], json!({ "ledgers": [], "held": [PROTECTED] }));
    let asked = std::fs::read_to_string(m.join("asked.log")).expect("stand-ins logged calls");
    let shutdowns: Vec<_> = asked
        .lines()
        .filter(|line| line.starts_with("xcrun simctl shutdown"))
        .collect();
    assert_eq!(
        shutdowns,
        [format!("xcrun simctl shutdown {LEFT}")],
        "{asked}"
    );
    let recorders: Vec<_> = asked
        .lines()
        .filter(|line| line.starts_with("pkill") && line.contains("simctl"))
        .collect();
    assert!(recorders.is_empty(), "{asked}");
    let scoped_lease = smix_lease::store::read(&leases, PROTECTED)
        .expect("read the scoped ledger")
        .expect("scoped ledger remains");
    assert_eq!(
        scoped_lease.known_resources().count(),
        2,
        "{scoped_lease:?}"
    );
    assert!(
        smix_lease::store::read(&leases, LEFT)
            .expect("read allowed ledger")
            .is_none()
    );
}
