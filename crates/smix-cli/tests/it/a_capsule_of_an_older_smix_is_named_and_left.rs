//! A capsule an older smix recorded in the checkout's store: `capsule up`
//! refuses while the record is there, `capsule down` names it, and neither
//! stops, starts, writes or removes anything for it.
#![cfg(unix)]

use super::a_device_change_is_read_back::Host;
use super::a_json_answer_is_one_object::object;
use super::a_runner_or_a_capsule_changed_is_read_back::{
    a_capsule_s_record, a_runner_that_hangs_up, capsule_file,
};
use super::a_scope_is_taken_in_turn::text;
use super::a_simulator_change_is_read_back::SIMULATOR;
use super::a_simulator_change_is_read_back::simulator;
use smix_lease::Resource;
use smix_lease::store::{LeaseDir, add_resource};

/// The record's bytes in the checkout's store.
fn in_the_store(host: &Host) -> Option<Vec<u8>> {
    let store = smix_store::Store::open(&host.dir.path().join(".smix")).expect("the store");
    store.capsules().get(SIMULATOR).expect("the store reads")
}

fn up(host: &Host, port: u16) -> std::process::Output {
    let line = [
        "capsule",
        "up",
        "--device",
        SIMULATOR,
        "--app",
        "a.b",
        "--no-capture",
    ];
    host.command(&line)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .output()
        .expect("smix runs")
}

/// `capsule up` refused, and nothing was asked, stopped or written.
fn refused(host: &Host, port: u16, kept: &Option<Vec<u8>>) {
    let asked = host.asked_xcrun();
    let out = up(host, port);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    for part in [
        "an older smix recorded a capsule".to_string(),
        format!("runner port {port}"),
        ".smix/kv".to_string(),
    ] {
        assert!(said.contains(&part), "{part:?} missing from: {said}");
    }
    let acts = host.asked_xcrun().split_off(asked.len());
    assert!(
        acts.iter().all(|l| l.starts_with("simctl list")),
        "{acts:?}"
    );
    assert!(!capsule_file(host).exists(), "{said}");
    assert_eq!(&in_the_store(host), kept, "{said}");
}

#[test]
fn a_capsule_of_an_older_smix_is_named_and_left() {
    let mut walked = 0;
    let host = Host::new("capsule-of-an-older-smix");
    host.xcrun(&simulator(&host));
    std::fs::create_dir_all(host.dir.path().join(".smix")).expect("a checkout");
    let (port, asked) = a_runner_that_hangs_up();
    {
        let store = smix_store::Store::open(&host.dir.path().join(".smix")).expect("the store");
        store
            .capsules()
            .put_json(SIMULATOR, &a_capsule_s_record(port))
            .expect("record it");
        store.sync().expect("on disk");
    }
    let kept = in_the_store(&host);
    assert!(kept.is_some());
    let mut runner = std::process::Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("a process");
    let proc = smix_lease::holder::identify_checked(runner.id())
        .expect("the process table answers")
        .expect("it runs");
    let row = Resource::Runner {
        port,
        proc,
        bundle: None,
        log: None,
    };
    add_resource(&LeaseDir::at(host.machine.join("leases")), SIMULATOR, row).expect("record it");

    refused(&host, port, &kept);
    assert!(
        runner.try_wait().expect("this test's").is_none(),
        "the runner was ended"
    );
    walked += 1;

    let line = ["capsule", "down", "--device", SIMULATOR];
    let out = host
        .command(&line)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .output();
    let said = text(&out.expect("smix runs"));
    assert!(said.contains("named here and not acted on"), "{said}");
    let line = ["capsule", "down", "--device", SIMULATOR, "--json"];
    let out = host
        .command(&line)
        .env("SMIX_RUNNER_PORT", port.to_string())
        .output()
        .expect("smix runs");
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let result = object(&out, "smix capsule down");
    assert_eq!(result["after"]["active"], false, "{result}");
    assert!(
        result["oldRecord"]
            .as_str()
            .is_some_and(|p| p.ends_with(".smix/kv")),
        "{result}"
    );
    assert!(
        runner.try_wait().expect("this test's").is_none(),
        "the runner was ended: {said}"
    );
    assert_eq!(asked.lock().expect("the request log").len(), 0, "{said}");
    assert_eq!(in_the_store(&host), kept, "{said}");
    walked += 1;

    // whether anything still answers on the recorded port changes nothing
    runner.kill().expect("this test's");
    runner.wait().expect("reap");
    let (_, free) = super::host_state_is_read_back::a_workspace("capsule-of-an-older-smix-port");
    {
        let store = smix_store::Store::open(&host.dir.path().join(".smix")).expect("the store");
        let record = a_capsule_s_record(free.port());
        store
            .capsules()
            .put_json(SIMULATOR, &record)
            .expect("record it");
        store.sync().expect("on disk");
    }
    let kept = in_the_store(&host);
    refused(&host, free.port(), &kept);
    walked += 1;

    {
        let store = smix_store::Store::open(&host.dir.path().join(".smix")).expect("the store");
        store
            .capsules()
            .delete(SIMULATOR)
            .expect("a person removes it");
        store.sync().expect("on disk");
    }
    let before = host.asked_xcrun().len();
    let out = up(&host, free.port());
    assert!(!text(&out).contains("an older smix"), "{}", text(&out));
    assert!(
        host.asked_xcrun().len() > before,
        "it went no further: {}",
        text(&out)
    );
    walked += 1;
    assert_eq!(walked, 4);
}
