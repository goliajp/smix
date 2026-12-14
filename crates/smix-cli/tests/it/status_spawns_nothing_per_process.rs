//! `smix status` and `smix sim list` read the process table in-process and
//! ask simctl once; `status` asks `lsof` and `pgrep` once each, however
//! many ledgers and processes there are, and says so when one of them
//! could not be run.
//!
//! They used to run `ps` three times per ledger row, `footprint` over
//! every simulator process (3.5 s of a 4.5 s `status` on a loaded Mac),
//! and `xcrun simctl list devices -j` once for the ledger check and again
//! for the listing.

use std::path::{Path, PathBuf};

fn scratch(tag: &str) -> super::scratch::Scratch {
    super::scratch::scratch(&format!("spawns-{tag}"))
}

/// A directory of stand-ins for `tools` that log their argv to `log` and
/// then run the real tool. A tool this host lacks gets no stand-in, so
/// smix meets its absence as it would without the shim.
fn shims(dir: &Path, log: &Path, tools: &[&str]) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in tools {
        let Some(real) = super::xcrun_stand_in::on_host_path(tool) else {
            continue;
        };
        let real = real.display();
        let shim = bin.join(tool);
        super::every_command_answers_in_json::executable(
            &shim,
            &format!(
                "#!/bin/sh\necho \"{tool} $*\" >> '{}'\nexec '{real}' \"$@\"\n",
                log.display()
            ),
        );
    }
    bin
}

/// A directory of stand-ins for `tools` that log their argv to `log` and
/// answer that nothing is there: no simulator, no listening socket, no
/// matching process. What smix reads is then the test's, not this host's.
pub(super) fn quiet(dir: &Path, log: &Path, tools: &[&str]) -> PathBuf {
    let bin = dir.join("quiet");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in tools {
        let stand_in = bin.join(tool);
        super::every_command_answers_in_json::executable(
            &stand_in,
            &format!(
                "#!/bin/sh
echo \"{tool} $*\" >> '{}'
case \"{tool} $*\" in
  'xcrun simctl list devices'*) echo '{{\"devices\":{{}}}}'; exit 0 ;;
  *) exit 1 ;;
esac
",
                log.display()
            ),
        );
    }
    bin
}

/// An SDK whose adb sees no devices and refuses anything but `version`
/// and `devices`, so the test asks nothing of a device on this host.
pub(super) fn empty_sdk(dir: &Path, log: &Path) -> PathBuf {
    let sdk = dir.join("sdk");
    let tools = sdk.join("platform-tools");
    std::fs::create_dir_all(&tools).unwrap();
    let adb = tools.join("adb");
    super::every_command_answers_in_json::executable(
        &adb,
        &format!(
            "#!/bin/sh
echo \"adb $*\" >> '{}'
case \"$1\" in
  version) exit 0 ;;
  devices) echo 'List of devices attached'; exit 0 ;;
  *) exit 1 ;;
esac
",
            log.display()
        ),
    );
    sdk
}

const EMULATOR: &str = "emulator-5998";
const SIMULATOR: &str = "00000000-0000-4000-8000-0000000005A1";

/// Ledger rows held by this test process — an emulator's and `simulators`
/// simulators', with identifiers of a made-up shape, each with a runner
/// row — so a probe has a holder to look up, the ledger check has a
/// simulator to ask simctl about, and the runners' half has rows to pair.
fn seed_ledger(machine: &Path, simulators: usize) {
    let leases = machine.join("leases");
    std::fs::create_dir_all(&leases).unwrap();
    let more: Vec<String> = (1..simulators)
        .map(|n| format!("00000000-0000-4000-8000-0000000005B{n}"))
        .collect();
    for id in [EMULATOR, SIMULATOR]
        .into_iter()
        .chain(more.iter().map(String::as_str))
    {
        let row = serde_json::json!({
            "deviceId": id,
            "holder": {
                "pid": std::process::id(),
                "startedAt": "Thu Jan  1 00:00:00 1970",
                "cmd": "the test",
            },
            "acquiredAt": "2026-11-29T00:00:00+00:00",
            "heartbeatAt": "2026-11-29T00:00:00+00:00",
            "resources": [{
                "kind": if id == EMULATOR { "androidRunner" } else { "runner" },
                "port": 1,
                "serial": id,
                "proc": { "pid": 1, "startedAt": "never", "cmd": "a runner that ended" },
            }],
        });
        std::fs::write(
            leases.join(format!("{id}.json")),
            serde_json::to_vec_pretty(&row).unwrap(),
        )
        .unwrap();
    }
}

/// What one `smix <args>` spawned, and how it ended.
struct Ran {
    spawned: Vec<String>,
    out: std::process::Output,
}

impl Ran {
    fn count(&self, tool: &str) -> usize {
        let prefix = format!("{tool} ");
        self.spawned
            .iter()
            .filter(|l| l.starts_with(&prefix))
            .count()
    }

    /// The survey of every listening socket and of the sessions, apart
    /// from the one `lsof` per port a runner is asked through.
    fn surveys(&self) -> (usize, usize) {
        let all_sockets = self
            .spawned
            .iter()
            .filter(|l| l.starts_with("lsof ") && l.contains("-FpPn"))
            .count();
        (all_sockets, self.count("pgrep"))
    }
}

/// Run `smix <args>` over `simulators` simulator ledgers and one
/// emulator's. `lsof` and `pgrep` are quiet stand-ins; with `host_path`
/// off, the stand-ins named in `on_path` are the only tools there are.
fn run(args: &[&str], tag: &str, simulators: usize, on_path: &[&str], host_path: bool) -> Ran {
    let dir = scratch(tag);
    let machine = dir.join("machine");
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    seed_ledger(&machine, simulators);
    let log = dir.join("spawned.log");
    std::fs::write(&log, "").unwrap();
    let quiet_bin = quiet(&dir, &log, on_path);
    let sdk = empty_sdk(&dir, &log);
    let path = if host_path {
        let bin = shims(&dir, &log, &["ps", "footprint", "xcrun"]);
        format!(
            "{}:{}:{}",
            quiet_bin.display(),
            bin.display(),
            super::xcrun_stand_in::host_path()
        )
    } else {
        quiet_bin.display().to_string()
    };
    // the machine's own adb server would list its emulators beside the stand-in's
    let nobody = super::nobody_listens::nobody_listens();
    let out = super::the_smix_binary::smix()
        .args(args)
        .current_dir(&work)
        .env("PATH", path)
        .env("SMIX_MACHINE_DIR", &machine)
        .env("ANDROID_HOME", &sdk)
        .env("ANDROID_ADB_SERVER_PORT", &nobody)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_TIMING")
        .output()
        .unwrap();
    let spawned = std::fs::read_to_string(&log).unwrap();
    let spawned = spawned.lines().map(str::to_owned).collect();
    std::fs::remove_dir_all(&dir).unwrap();
    Ran { spawned, out }
}

fn spawned_by(args: &[&str], tag: &str) -> Vec<String> {
    let ran = run(args, tag, 1, &["lsof", "pgrep"], true);
    assert!(
        ran.out.status.success(),
        "smix {args:?}: {}",
        String::from_utf8_lossy(&ran.out.stderr)
    );
    ran.spawned
}

fn check(args: &[&str], tag: &str) {
    let spawned = spawned_by(args, tag);
    let banned: Vec<_> = spawned
        .iter()
        .filter(|l| l.starts_with("ps ") || l.starts_with("footprint "))
        .collect();
    assert!(banned.is_empty(), "smix {args:?} ran {banned:?}");
    let to_a_device: Vec<_> = spawned
        .iter()
        .filter(|l| {
            l.starts_with("adb ") && !l.starts_with("adb version") && !l.starts_with("adb devices")
        })
        .collect();
    assert!(
        to_a_device.is_empty(),
        "smix {args:?} asked adb {to_a_device:?}"
    );
    assert!(
        spawned.iter().any(|l| l.starts_with("adb devices")),
        "the stand-in adb was never asked, so this test did not see smix's adb: {spawned:?}"
    );
    let lists = spawned
        .iter()
        .filter(|l| l.starts_with("xcrun simctl list devices"))
        .count();
    // the stand-in xcrun is on every PATH here, Linux included, so a count
    // of zero would mean the shim never saw smix's simctl
    assert_eq!(
        lists, 1,
        "smix {args:?} listed simulators {lists} times: {spawned:?}"
    );
}

#[test]
fn status_reads_the_process_table_itself() {
    check(&["status"], "status");
}

#[test]
fn sim_list_reads_the_process_table_itself_and_lists_once() {
    check(&["sim", "list", "--json"], "simlist");
}

#[test]
fn status_asks_lsof_and_pgrep_once_each_however_many_ledgers_there_are() {
    for simulators in [1, 4] {
        let ran = run(
            &["status", "--all", "--json"],
            "survey",
            simulators,
            &["lsof", "pgrep"],
            true,
        );
        let said: serde_json::Value = serde_json::from_slice(&ran.out.stdout).expect("json");
        assert_eq!(
            said["runners"].as_array().map(Vec::len),
            Some(simulators + 1),
            "one runner row per ledger: {said}"
        );
        assert_eq!(
            ran.surveys(),
            (1, 1),
            "with {simulators} simulator ledger(s): {:?}",
            ran.spawned
        );
    }
}

/// A host with no `xcrun` at all, as Linux is: `status` and `sim list`
/// still answer, and list no simulator.
#[test]
fn a_host_without_xcrun_still_answers_status_and_sim_list() {
    let tools = ["lsof", "pgrep"];
    let status = run(&["status"], "no-xcrun-status", 1, &tools, false);
    assert!(
        status.out.status.success(),
        "{}",
        String::from_utf8_lossy(&status.out.stderr)
    );
    assert_eq!(status.count("xcrun"), 0, "{:?}", status.spawned);
    // the stand-ins on this PATH were asked, so smix ran with it
    assert_eq!(status.surveys(), (1, 1), "{:?}", status.spawned);

    let list = run(
        &["sim", "list", "--json"],
        "no-xcrun-list",
        1,
        &tools,
        false,
    );
    assert!(
        list.out.status.success(),
        "{}",
        String::from_utf8_lossy(&list.out.stderr)
    );
    let said: serde_json::Value = serde_json::from_slice(&list.out.stdout).expect("json");
    assert_eq!(
        said,
        serde_json::json!({ "devices": [], "ok": true }),
        "no simulator is listed"
    );
    assert_eq!(list.count("xcrun"), 0, "{:?}", list.spawned);
}

/// An Android runner has no socket on this host, so one emulator is
/// answered for without the survey; a simulator's runner is found by it.
#[test]
fn one_device_is_surveyed_only_when_its_runner_would_listen_here() {
    let tools = ["lsof", "pgrep"];
    let emulator = run(
        &["status", "--device", EMULATOR, "--json"],
        "one-e",
        1,
        &tools,
        true,
    );
    assert!(emulator.out.status.success());
    assert_eq!(emulator.surveys(), (0, 0), "{:?}", emulator.spawned);
    let said: serde_json::Value = serde_json::from_slice(&emulator.out.stdout).expect("json");
    assert_eq!(said["runners"][0]["seen"], "process-gone", "{said}");

    let simulator = run(
        &["status", "--device", SIMULATOR, "--json"],
        "one-s",
        1,
        &tools,
        true,
    );
    assert_eq!(simulator.surveys(), (1, 1), "{:?}", simulator.spawned);
}

/// `lsof` that cannot be run found no listener, which is not "nothing is
/// listening": every simulator runner would read `ledger-only` with `ok`.
#[test]
fn a_survey_tool_that_cannot_be_run_is_named_not_read_as_nothing_there() {
    for (missing, present) in [("lsof", "pgrep"), ("pgrep", "lsof")] {
        let ran = run(
            &["status", "--all", "--json"],
            "no-tool",
            1,
            &[present, "xcrun"],
            false,
        );
        let stderr = String::from_utf8_lossy(&ran.out.stderr);
        assert_eq!(
            ran.out.status.code(),
            Some(1),
            "without {missing}: {stderr}"
        );
        let said: serde_json::Value = serde_json::from_slice(&ran.out.stdout).expect("json");
        assert_eq!(said["ok"], false, "without {missing}: {said}");
        let named: Vec<&str> = stderr
            .lines()
            .filter(|l| l.contains("could not be run"))
            .collect();
        assert_eq!(named.len(), 1, "without {missing}: {stderr}");
        assert!(
            named[0].contains(&format!("`{missing}`")),
            "without {missing}: {stderr}"
        );
        // the survey stops at the first tool it cannot run
        let asked = usize::from(present == "lsof");
        assert_eq!(ran.count(present), asked, "{:?}", ran.spawned);
    }
}
