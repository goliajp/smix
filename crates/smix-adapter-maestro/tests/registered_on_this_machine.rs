//! A flow reads a device's kind from this machine's registry.
//!
//! Device records moved from each checkout to the machine in 4.0. The flow
//! entrance kept reading only the checkout's book, so a phone registered
//! the way smix registers phones now was taken for a simulator there:
//! driven through simctl, and without the guard that stops a flow from
//! changing the phone owner's clipboard, location, photos and animations.
//!
//! Its own test binary: it sets `SMIX_MACHINE_DIR`, which other tests in
//! a shared binary would read.

use smix_simctl::registry::{DeviceKind, RegisteredSim, SimRegistry};

#[test]
fn a_phone_registered_on_this_machine_is_a_phone_to_a_flow() {
    let machine = tempfile::tempdir().expect("machine dir");
    let udid = "00008000-000A000000000001";
    let row: RegisteredSim = serde_json::from_value(serde_json::json!({
        "deviceName": "phone", "kind": "physicalIos", "udid": udid,
        "runtime": "", "deviceType": "",
    }))
    .expect("a registry row");
    SimRegistry::register(&machine.path().join("devices"), "phone", row).expect("register");
    // SAFETY: this binary has one test, so nothing reads the environment
    // while it changes.
    unsafe { std::env::set_var("SMIX_MACHINE_DIR", machine.path()) };
    assert_eq!(
        smix_adapter_maestro::registered_device(udid),
        smix_adapter_maestro::Registration::Registered(DeviceKind::PhysicalIos, false)
    );
}
