//! A physical device is driven only when the command names it.
//!
//! The first device registered from a project becomes the one `smix run`
//! there uses when no `--device` is given. A phone registered first would
//! then be driven by every bare `smix run` in that tree. So a phone is
//! never recorded as a project's default, and a default that names one
//! (written by an older smix, or by hand) stops the run instead of
//! starting it.
//!
//! No device is involved: the identifiers are made up, the machine
//! directory is a temporary one, and the adb on the path lists nothing.

use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SERIAL: &str = "MADEUP0DEFAULT0SERIAL";

struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        for sub in ["machine", "tree", "sdk/platform-tools"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        // an adb that sees nothing, so no device on this host is asked
        let adb = dir.path().join("sdk/platform-tools/adb");
        std::fs::write(
            &adb,
            "#!/bin/sh\ncase \"$1\" in\n  version) exit 0 ;;\n  devices) echo 'List of devices attached'; exit 0 ;;\n  *) exit 1 ;;\nesac\n",
        )
        .unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        Place { dir }
    }

    fn tree(&self) -> PathBuf {
        self.dir.path().join("tree")
    }

    fn devices(&self) -> PathBuf {
        self.dir.path().join("machine").join("devices")
    }

    /// The key the tree's default device is stored under.
    fn project(&self) -> String {
        std::fs::canonicalize(self.tree())
            .expect("canonical tree")
            .to_string_lossy()
            .into_owned()
    }

    fn smix(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(args)
            .current_dir(self.tree())
            .env("SMIX_MACHINE_DIR", self.dir.path().join("machine"))
            .env("HOME", self.dir.path().join("machine"))
            .env("ANDROID_HOME", self.dir.path().join("sdk"))
            .env_remove("ANDROID_SDK_ROOT")
            .env_remove("SMIX_SIMS_JSON")
            .env_remove("SMIX_RUNNER_PORT")
            .env_remove("SMIX_DEVICE")
            .output()
            .expect("run smix")
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn a_flow(tree: &Path) -> PathBuf {
    let flow = tree.join("flow.yaml");
    std::fs::write(
        &flow,
        "appId: com.example.madeup\n---\n- assertVisible: Welcome\n",
    )
    .unwrap();
    flow
}

#[test]
fn a_phone_registered_first_does_not_become_the_project_default() {
    let place = Place::new();
    let out = place.smix(&[
        "sim",
        "register",
        "phone",
        "--device",
        SERIAL,
        "--kind",
        "physical-android",
    ]);
    let said = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "the registration failed:\n{said}");
    let pointer = SimRegistry::project_alias(&place.devices(), &place.project()).expect("read");
    assert_eq!(
        pointer, None,
        "a physical device was recorded as the project's default:\n{said}"
    );
    assert!(
        said.contains("--device phone") && !said.contains("is this project's default device"),
        "the registration says the phone has to be named each time:\n{said}"
    );
}

#[test]
fn a_default_that_names_a_phone_stops_the_run() {
    let place = Place::new();
    SimRegistry::register(
        &place.devices(),
        "phone",
        RegisteredSim {
            device_name: "phone".into(),
            kind: DeviceKind::PhysicalAndroid,
            destructive_opt_in: false,
            udid: SERIAL.into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
            runner_bundle_prefix: None,
        },
    )
    .expect("register on the disposable machine");
    SimRegistry::set_project_alias(&place.devices(), &place.project(), "phone")
        .expect("the pointer an older smix left");
    let flow = a_flow(&place.tree());
    // a port nothing listens on, so a run that starts anyway reaches nobody
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        l.local_addr().expect("addr").port()
    };
    let out = place.smix(&[
        "run",
        "--runner-port",
        &port.to_string(),
        flow.to_str().unwrap(),
    ]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("phone")
            && err.contains("physical device")
            && err.contains("--device phone")
            && err.contains("nothing was run"),
        "the run names the default it will not drive and how to name it:\n{err}"
    );
}
