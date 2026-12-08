//! A command reads the device registry once, however many questions it
//! asks about the device it names.
//!
//! Resolving a name, its kind, its port and the names a scope check
//! matches each opened the registry again: five to nine times for one
//! `smix tap`, seventeen for a `smix sim resolve` on a machine with a
//! scope of thirteen devices. Counted from the command's own
//! `SMIX_TIMING` report.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Machine {
    dir: PathBuf,
}

impl Machine {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "smix-resolved-once-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        for sub in ["machine", "work", "avd", "sdk/platform-tools"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(dir.join("avd/fake_avd.ini"), "").unwrap();
        // an adb that sees nothing, so no device on this host is asked
        let adb = dir.join("sdk/platform-tools/adb");
        std::fs::write(
            &adb,
            "#!/bin/sh\ncase \"$1\" in\n  version) exit 0 ;;\n  devices) echo 'List of devices attached'; exit 0 ;;\n  *) exit 1 ;;\nesac\n",
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        Machine { dir }
    }

    fn smix(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(args)
            .current_dir(self.dir.join("work"))
            .env("SMIX_MACHINE_DIR", self.dir.join("machine"))
            .env("ANDROID_AVD_HOME", self.dir.join("avd"))
            .env("ANDROID_HOME", self.dir.join("sdk"))
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("SMIX_RUNNER_PORT")
            .env("SMIX_TIMING", "1")
            .output()
            .unwrap()
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn registry_opens(out: &Output, devices: &Path) -> usize {
    let wanted = format!("store open {}", devices.display());
    String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.starts_with("timing:") && l.ends_with(&wanted))
        .count()
}

#[test]
fn tap_tree_and_resolve_each_read_the_registry_once() {
    let m = Machine::new("all");
    let registered = m.smix(&[
        "sim",
        "register",
        "phone-emu",
        "--device",
        "emulator-5998",
        "--kind",
        "emulator",
        "--avd",
        "fake_avd",
        "--runner-port",
        "1",
    ]);
    assert!(
        registered.status.success(),
        "{}",
        String::from_utf8_lossy(&registered.stderr)
    );
    let devices = m.dir.join("machine/devices");
    for args in [
        &["tree", "--device", "phone-emu"][..],
        &["tap", "--device", "phone-emu", "id:nothing"][..],
        &["sim", "resolve", "--device", "phone-emu"][..],
    ] {
        let out = m.smix(args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("timing: total"),
            "smix {args:?} reported no timing: {stderr}"
        );
        assert_eq!(
            registry_opens(&out, &devices),
            1,
            "smix {args:?} opened the registry other than once: {stderr}"
        );
    }
}
