//! Public simulator startup under isolated machine state and instrumented host tools.
#![cfg(unix)]

use smix_capsule::{
    bring_up::{RunnerRequest, bring_up},
    runner::{RunnerTarget, machine_leases},
};
use smix_lease::{Resource, holder, store};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const DEVICE: &str = "00000000-0000-4000-8000-0000000000C9";

fn executable(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn simulator_admission() {
    if let Ok(case) = env::var("C9_ADMISSION_CASE") {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(check(&case));
        return;
    }
    for case in [
        "budget",
        "cold",
        "warm-owned",
        "external",
        "booting",
        "unknown",
        "missing",
        "corrupt",
        "foreign",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        executable(
            root,
            "xcrun",
            r#"echo "$*" >> trace
case "$*" in
  "simctl list devices -j") cat devices.json ;;
  "simctl bootstatus $C9_DEVICE -b") exit 0 ;;
  *) exit 64 ;;
esac"#,
        );
        executable(
            root,
            "sysctl",
            r#"case "$2" in hw.memsize) echo 68719476736 ;; kern.memorystatus_vm_pressure_level) echo 1 ;; *) exit 64 ;; esac"#,
        );
        executable(
            root,
            "memory_pressure",
            "echo 'System-wide memory free percentage: 90%'",
        );
        // the only adb is one that fails, so a /usr/bin/adb on the PATH
        // below does not start a server that finds the machine's emulators
        let tools = root.join("no-adb-sdk/platform-tools");
        std::fs::create_dir_all(&tools).unwrap();
        executable(&tools, "adb", "exit 1");
        let run = Command::new(env::current_exe().unwrap())
            .args(["--exact", "simulator_admission", "--nocapture"])
            .current_dir(root)
            .env_clear()
            // nothing listens on port 1: the machine's adb server is not asked
            .env("ANDROID_ADB_SERVER_PORT", "1")
            .env("ANDROID_HOME", root.join("no-adb-sdk"))
            .env("HOME", root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("SMIX_MACHINE_DIR", root)
            .env("SMIX_SIMS_JSON", root.join("registry.json"))
            .env("C9_DEVICE", DEVICE)
            .env("C9_ADMISSION_CASE", case)
            .env("SMIX_HEAVY_DEVICES_ALONE", "0")
            .env(
                "SMIX_DEVICE_BUDGET_GIB",
                if matches!(case, "budget" | "warm-owned") {
                    "1"
                } else {
                    "4096"
                },
            )
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{case}: {}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

async fn check(case: &str) {
    let state = match case {
        "warm-owned" | "external" => "Booted",
        "booting" => "Booting",
        "unknown" => "Shutting Down",
        _ => "Shutdown",
    };
    let id = if case == "missing" { "OTHER" } else { DEVICE };
    let inventory = serde_json::json!({"devices":{"iOS":[{"udid":id,"name":"iPhone","state":state,"isAvailable":true}]}});
    fs::write("devices.json", inventory.to_string()).unwrap();
    fs::write("trace", "").unwrap();
    let leases = machine_leases().unwrap();
    let path = store::lease_path(&leases, DEVICE).unwrap();
    let mut foreign = None;
    if matches!(case, "warm-owned" | "foreign") {
        store::record_boot(&leases, DEVICE, true).unwrap();
        if case == "foreign" {
            let sleeper = Command::new("/bin/sleep").arg("30").spawn().unwrap();
            let mut lease = store::read(&leases, DEVICE).unwrap().unwrap();
            lease.holder = holder::identify_checked(sleeper.id()).unwrap().unwrap();
            store::write(&leases, &lease).unwrap();
            foreign = Some(sleeper);
        }
    } else if case == "corrupt" {
        fs::create_dir_all(leases.path()).unwrap();
        fs::write(&path, "{broken").unwrap();
    }
    let before = fs::read(&path).ok();
    let root = env::current_dir().unwrap();
    let request = RunnerRequest::Apple {
        target: RunnerTarget::Simulator,
        bundle: Some("dev.fixture"),
        project: None,
        options: Default::default(),
    };
    let error = bring_up(
        &smix_target::Host::open(&root),
        &root,
        DEVICE,
        6000,
        request,
        |claim| async move {
            fs::write("prepare", format!("{claim:?}")).unwrap();
            Err("capture boundary".into())
        },
    )
    .await
    .unwrap_err()
    .to_string();
    if let Some(mut child) = foreign {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    let (reason, boot_count, ownership, preparation) = match case {
        "cold" => ("capture boundary", 1, Some(true), Some("ClaimAsOurs")),
        "warm-owned" => ("capture boundary", 1, Some(true), Some("LeaveUnclaimed")),
        "external" | "booting" => ("was not started by smix", 1, Some(false), None),
        "budget" => ("not booting", 0, None, None),
        "unknown" => ("simulator state is", 0, None, None),
        "missing" => ("device missing", 0, None, None),
        "foreign" => ("held by pid", 0, None, None),
        "corrupt" => ("malformed", 0, None, None),
        _ => unreachable!(),
    };
    assert!(error.contains(reason), "{case}: {error}");
    let trace = fs::read_to_string("trace").unwrap();
    assert_eq!(
        trace.matches("simctl bootstatus ").count(),
        boot_count,
        "{case}: {trace}"
    );
    assert_eq!(fs::read_to_string("prepare").ok().as_deref(), preparation);
    if matches!(case, "foreign" | "corrupt") {
        assert!(trace.is_empty(), "{trace}");
    }
    if let Some(expected) = ownership {
        let lease = store::read(&leases, DEVICE).unwrap().unwrap();
        let boots: Vec<_> = lease
            .known_resources()
            .filter_map(|r| match r {
                Resource::Booted { by_us, .. } => Some(*by_us),
                _ => None,
            })
            .collect();
        assert_eq!(boots, [expected]);
    } else {
        assert_eq!(fs::read(path).ok(), before);
    }
}

#[test]
fn android_admission_requires_the_exact_ready_serial() {
    const SERIAL: &str = "emulator-6554";
    if env::var_os("C9_ANDROID_ADMISSION").is_some() {
        for (rows, ready) in [
            ("emulator-65540 device", false),
            ("emulator-6554 offline\nemulator-65540 device", false),
            ("emulator-6554 unauthorized", false),
            ("emulator-6554 device", true),
        ] {
            fs::write("devices", rows).unwrap();
            let error = smix_capsule::runner_android::up(Path::new("."), SERIAL, 0, 1)
                .unwrap_err()
                .to_string();
            // A ready, unclaimed emulator reaches the ownership check.
            let expected = if ready {
                "nobody has claimed it"
            } else {
                "adb has no ready device"
            };
            assert!(error.contains(expected), "{rows}: {error}");
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let sdk = dir.path().join("platform-tools");
    fs::create_dir(&sdk).unwrap();
    executable(
        &sdk,
        "adb",
        r#"case "$*" in
  version) echo 'Android Debug Bridge version 1.0.41' ;;
  devices|'devices -l') cat devices ;;
  *) exit 64 ;;
esac"#,
    );
    let run = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "android_admission_requires_the_exact_ready_serial",
            "--nocapture",
        ])
        .current_dir(dir.path())
        .env_clear()
        // nothing listens on port 1: the machine's adb server, which lists
        // its real emulators, is not asked
        .env("ANDROID_ADB_SERVER_PORT", "1")
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir.path())
        .env("TMPDIR", dir.path())
        .env("ANDROID_HOME", dir.path())
        .env("SMIX_MACHINE_DIR", dir.path())
        .env("C9_ANDROID_ADMISSION", "1")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}
