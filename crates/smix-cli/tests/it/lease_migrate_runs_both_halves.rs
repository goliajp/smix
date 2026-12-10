//! `smix lease migrate` moves two books out of a checkout: its device
//! ledgers and its device registry. Each half runs whatever the other
//! found, and `--from` names the checkout the same way for both.
//!
//! Everything here is a temporary directory; the device ids are made up.

use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LEDGER_ID: &str = "0E0E0E0E-1111-2222-3333-777777777777";
const REGISTERED_ID: &str = "0D0D0D0D-1111-2222-3333-666666666666";

fn holder(pid: u32) -> ProcIdentity {
    ProcIdentity {
        pid,
        started_at: "Thu Sep 24 10:00:00 2026".into(),
        cmd: "smix run flow.yaml".into(),
    }
}

fn a_ledger(dir: &Path, pid: u32) {
    let leases = LeaseDir::at(dir.to_path_buf());
    smix_lease::store::add_resource(&leases, LEDGER_ID, Resource::Booted { by_us: true })
        .expect("write a ledger");
    smix_lease::store::set_holder(&leases, LEDGER_ID, holder(pid)).expect("name its holder");
}

/// A checkout holding one registered device and one device ledger.
fn a_checkout(root: &Path) -> PathBuf {
    let smix = root.join("checkout").join(".smix");
    std::fs::create_dir_all(&smix).unwrap();
    SimRegistry::register(
        &smix,
        "dev",
        RegisteredSim {
            device_name: "dev".into(),
            kind: DeviceKind::Simulator,
            destructive_opt_in: false,
            udid: REGISTERED_ID.into(),
            runtime: String::new(),
            device_type: String::new(),
            avd_name: None,
            locale: None,
            runner_port: None,
        },
    )
    .expect("register in the checkout");
    a_ledger(&smix.join("leases"), 111_111);
    root.join("checkout")
}

fn migrate(root: &Path, machine: &Path, from: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["lease", "migrate", "--from"])
        .arg(from)
        .current_dir(root)
        .env("SMIX_MACHINE_DIR", machine)
        .env("HOME", machine)
        .env_remove("SMIX_SIMS_JSON")
        .output()
        .expect("run smix lease migrate")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn registered_on(machine: &Path) -> bool {
    SimRegistry::load(&machine.join("devices"))
        .is_ok_and(|reg| reg.lookup("dev").is_some_and(|s| s.udid == REGISTERED_ID))
}

fn ledger_on(machine: &Path) -> Option<u32> {
    smix_lease::store::read(&LeaseDir::at(machine.join("leases")), LEDGER_ID)
        .expect("read the machine ledger")
        .map(|l| l.holder.pid)
}

/// One device has a ledger in both places under two holders. That stops
/// its ledger from moving; it says nothing about the registry.
#[test]
fn a_ledger_in_two_places_does_not_keep_the_registry_from_moving() {
    let root = tempfile::tempdir().expect("tempdir");
    let checkout = a_checkout(root.path());
    let machine = root.path().join("machine");
    a_ledger(&machine.join("leases"), 222_222);

    let out = migrate(root.path(), &machine, &checkout);
    let said = said(&out);

    assert!(
        said.contains("had a ledger in two places"),
        "the ledger conflict is reported:\n{said}"
    );
    assert_eq!(
        ledger_on(&machine),
        Some(222_222),
        "the machine's ledger was left as it was"
    );
    assert!(
        registered_on(&machine),
        "the checkout's registry did not move because a ledger could not:\n{said}"
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "one half failed, so the command did:\n{said}"
    );
}

/// The checkout, its `.smix`, and its `.smix/leases` name the same
/// checkout, and each of the two halves finds its book from any of them.
#[test]
fn from_names_a_checkout_three_ways_and_both_halves_read_each() {
    let root = tempfile::tempdir().expect("tempdir");
    let checkout = a_checkout(root.path());
    let forms = [
        checkout.clone(),
        checkout.join(".smix"),
        checkout.join(".smix").join("leases"),
    ];
    let mut read = 0usize;
    for (i, from) in forms.iter().enumerate() {
        let machine = root.path().join(format!("machine-{i}"));
        let out = migrate(root.path(), &machine, from);
        let said = said(&out);
        assert!(out.status.success(), "--from {}:\n{said}", from.display());
        assert_eq!(
            ledger_on(&machine),
            Some(111_111),
            "--from {}: the ledger did not move:\n{said}",
            from.display()
        );
        assert!(
            registered_on(&machine),
            "--from {}: the registry did not move:\n{said}",
            from.display()
        );
        read += 1;
    }
    assert_eq!(read, 3);
}

/// Both halves fail: the object's cause is the ledgers', the half the
/// sentence names first, and each half keeps its own cause in `steps`.
#[test]
fn both_halves_that_failed_each_keep_their_cause() {
    let root = tempfile::tempdir().expect("tempdir");
    let checkout = a_checkout(root.path());
    let machine = root.path().join("machine");
    a_ledger(&machine.join("leases"), 222_222);
    // a file where the machine's registry keeps its directory
    std::fs::write(machine.join("devices"), "").expect("a file in the way");

    let out = Command::new(env!("CARGO_BIN_EXE_smix"))
        .args(["lease", "migrate", "--json", "--from"])
        .arg(&checkout)
        .current_dir(root.path())
        .env("SMIX_MACHINE_DIR", &machine)
        .env("HOME", &machine)
        .env_remove("SMIX_SIMS_JSON")
        .output()
        .expect("run smix lease migrate");
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    let printed: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("one JSON object on stdout");
    let steps = printed["steps"].as_array();
    assert_eq!(
        steps.map(Vec::len),
        Some(2),
        "both halves listed: {printed}"
    );
    let steps = steps.expect("listed");
    assert_eq!(steps[0]["step"], "ledgers", "{printed}");
    assert_eq!(steps[0]["cause"], "host", "{printed}");
    assert_eq!(
        steps[0]["message"],
        "the ledgers: 1 device(s) had a ledger in two places and were left alone",
        "{printed}"
    );
    assert_eq!(steps[1]["step"], "registry", "{printed}");
    assert_eq!(steps[1]["cause"], "host", "{printed}");
    let registry = steps[1]["message"]
        .as_str()
        .expect("the registry's sentence");
    assert!(registry.starts_with("the registry: "), "{printed}");
    assert_eq!(printed["cause"], steps[0]["cause"], "{printed}");
    let message = format!(
        "{}\n{registry}",
        steps[0]["message"].as_str().expect("said")
    );
    assert_eq!(printed["message"], message.as_str(), "{printed}");
}
