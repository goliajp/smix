//! The same for `sim delete`: each fact it reads before it removes a
//! device, and each way a fact is not read, has somebody it belongs to.

use super::a_device_change_is_read_back::Host;
use super::a_setting_command_failure_says_whose_it_is_made::refused;
use super::a_simulator_change_is_read_back::{SIMULATOR, simulator};

/// A host whose `simctl` lists the one stand-in simulator, shut down.
fn host(tag: &str) -> Host {
    let host = Host::new(tag);
    host.xcrun(&simulator(&host));
    host
}

fn made_by_smix(host: &Host) {
    smix_lease::owners::created::record_created(&host.machine, SIMULATOR, "ios")
        .expect("the machine directory is writable");
}

#[test]
fn a_delete_that_is_refused_says_whose_failure_it_is() {
    let mut driven = 0;
    let mut wrong = Vec::new();
    let delete = |device: &'static str| ["sim", "delete", "--device", device];

    // a device smix has no record of making: the caller named it
    refused(
        &host("delete-not-made"),
        &delete(SIMULATOR),
        &format!("{SIMULATOR} was not made by `smix sim create`: smix sim delete only removes"),
        "flow",
        &mut wrong,
    );
    driven += 1;

    // a name no record can be kept under: the caller's
    refused(
        &host("delete-not-a-name"),
        &delete("made/up"),
        "\"made/up\" cannot name a device record",
        "flow",
        &mut wrong,
    );
    driven += 1;

    // the record is there and is not one: a file of this machine's
    let unreadable = host("delete-unreadable");
    let records = unreadable.machine.join("created");
    std::fs::create_dir_all(&records).expect("writable");
    std::fs::write(records.join(SIMULATOR), "{ not a record").expect("writable");
    refused(
        &unreadable,
        &delete(SIMULATOR),
        &format!(
            "{} is not a device record: ",
            records.join(SIMULATOR).display()
        ),
        "host",
        &mut wrong,
    );
    driven += 1;

    // smix made it and it is running: the device's state
    let running = host("delete-running");
    made_by_smix(&running);
    std::fs::write(running.at("on"), "").expect("writable");
    refused(
        &running,
        &delete(SIMULATOR),
        &format!(
            "{SIMULATOR} is running; shut it down first: smix sim shutdown --device {SIMULATOR}"
        ),
        "device",
        &mut wrong,
    );
    driven += 1;

    // smix made it and simctl no longer lists it
    let gone = host("delete-unlisted");
    made_by_smix(&gone);
    std::fs::write(gone.at("unlisted"), "").expect("writable");
    refused(
        &gone,
        &delete(SIMULATOR),
        &format!(
            "cannot tell whether {SIMULATOR} is running: simctl does not list {SIMULATOR}; \
             {SIMULATOR} was not deleted"
        ),
        "device",
        &mut wrong,
    );
    driven += 1;

    assert_eq!(wrong, Vec::<String>::new(), "whose failure each is");
    assert_eq!(driven, 5);
}
