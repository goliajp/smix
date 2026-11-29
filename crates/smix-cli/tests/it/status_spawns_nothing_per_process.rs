//! `smix status` and `smix sim list` read the process table in-process and
//! ask simctl once.
//!
//! They used to run `ps` three times per ledger row, `footprint` over
//! every simulator process (3.5 s of a 4.5 s `status` on a loaded Mac),
//! and `xcrun simctl list devices -j` once for the ledger check and again
//! for the listing.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "smix-spawns-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A directory of stand-ins for `tools` that log their argv to `log` and
/// then run the real tool. A tool this host lacks gets no stand-in, so
/// smix meets its absence as it would without the shim.
fn shims(dir: &Path, log: &Path, tools: &[&str]) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for tool in tools {
        let Ok(out) = Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
        else {
            continue;
        };
        let real = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if real.is_empty() {
            continue;
        }
        let shim = bin.join(tool);
        std::fs::write(
            &shim,
            format!(
                "#!/bin/sh\necho \"{tool} $*\" >> '{}'\nexec '{real}' \"$@\"\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

/// An SDK whose adb sees no devices and refuses anything but `version`
/// and `devices`, so the test asks nothing of a device on this host.
fn empty_sdk(dir: &Path, log: &Path) -> PathBuf {
    let sdk = dir.join("sdk");
    let tools = sdk.join("platform-tools");
    std::fs::create_dir_all(&tools).unwrap();
    let adb = tools.join("adb");
    std::fs::write(
        &adb,
        format!(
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
    )
    .unwrap();
    std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
    sdk
}

/// Two ledger rows held by this test process — an emulator's and a
/// simulator's, with identifiers of a made-up shape — so a probe has a
/// holder to look up and the ledger check has a simulator to ask simctl
/// about.
fn seed_ledger(machine: &Path) {
    let leases = machine.join("leases");
    std::fs::create_dir_all(&leases).unwrap();
    for id in ["emulator-5998", "00000000-0000-4000-8000-0000000005A1"] {
        let row = serde_json::json!({
            "deviceId": id,
            "holder": {
                "pid": std::process::id(),
                "startedAt": "Thu Jan  1 00:00:00 1970",
                "cmd": "the test",
            },
            "acquiredAt": "2026-11-29T00:00:00+00:00",
            "heartbeatAt": "2026-11-29T00:00:00+00:00",
            "resources": [],
        });
        std::fs::write(
            leases.join(format!("{id}.json")),
            serde_json::to_vec_pretty(&row).unwrap(),
        )
        .unwrap();
    }
}

fn spawned_by(args: &[&str], tag: &str) -> Vec<String> {
    let dir = scratch(tag);
    let machine = dir.join("machine");
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    seed_ledger(&machine);
    let log = dir.join("spawned.log");
    std::fs::write(&log, "").unwrap();
    let bin = shims(&dir, &log, &["ps", "footprint", "xcrun"]);
    let sdk = empty_sdk(&dir, &log);
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(args)
        .current_dir(&work)
        .env("PATH", path)
        .env("SMIX_MACHINE_DIR", &machine)
        .env("ANDROID_HOME", &sdk)
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("SMIX_TIMING")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "smix {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let spawned = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    std::fs::remove_dir_all(&dir).unwrap();
    spawned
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
    // once where there is an xcrun to ask; a count of zero on a Mac would
    // mean the stand-in never saw smix's simctl
    let expected = usize::from(cfg!(target_os = "macos"));
    assert_eq!(
        lists, expected,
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
