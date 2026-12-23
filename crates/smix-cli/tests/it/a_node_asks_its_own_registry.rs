//! `smix run --nodes` runs each node's flows with the smix of that machine,
//! and a phone's opt-in is asked of the registry there: the one on this
//! machine allows nothing on another.
//!
//! The node is this machine's smix over a registry and tools of its own,
//! started by a stand-in `ssh` that runs the command it is given.

use super::a_device_change_is_read_back::{APP, Host};
use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::text;
use super::every_command_answers_in_json::executable;

const PHONE: &str = "FAKEPHONE01";

/// A machine that has the phone attached and registered.
fn machine(tag: &str) -> Host {
    let host = Host::with_adb(
        tag,
        &format!("devices*) echo 'List of devices attached'; echo '{PHONE}\tdevice'; exit 0;;"),
    );
    let kind = "physical-android";
    let out = host.run(&[
        "sim", "register", "made-up", "--device", PHONE, "--kind", kind,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    host
}

fn opt_in(host: &Host) {
    let out = host.run(&["sim", "allow-destructive", "--device", PHONE]);
    assert!(out.status.success(), "{}", text(&out));
}

/// Lay `node` out as a prepared checkout, and reach it from `host`.
fn reach_the_node(host: &Host, node: &Host, adb_port: u16, runner_port: u16) {
    let repo = node.dir.path().join("repo");
    let built = repo.join("target/release");
    std::fs::create_dir_all(&built).expect("the node's checkout");
    std::fs::create_dir_all(repo.join("crates")).expect("the node's checkout");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_smix"), built.join("smix")).expect("its smix");
    std::fs::write(repo.join("target/.smix-fed-stamp"), "").expect("its stamp");
    let flow = format!("appId: {APP}\n---\n- clearState\n");
    for dir in [repo.as_path(), host.dir.path()] {
        std::fs::write(dir.join("wipe.yaml"), &flow).expect("a flow file");
    }
    let roster = format!(
        "nodes:\n  - name: far\n    host: far\n    repo: {}\n    runnerPort: {runner_port}\n    \
         devices: [{{ device: {PHONE}, platform: android }}]\n",
        repo.display()
    );
    std::fs::write(host.at("nodes.yaml"), roster).expect("a roster");
    let bin = host.dir.path().join("bin");
    std::fs::create_dir_all(&bin).expect("the temp dir is writable");
    let sdk = node.dir.path().join("sdk");
    executable(
        &bin.join("ssh"),
        &format!(
            "#!/bin/sh\n\
             SMIX_MACHINE_DIR='{machine}' HOME='{machine}' ANDROID_HOME='{sdk}'\n\
             ANDROID_ADB_SERVER_PORT='{adb_port}'\n\
             PATH='{sdk}/platform-tools':\"$PATH\"\n\
             export SMIX_MACHINE_DIR HOME ANDROID_HOME ANDROID_ADB_SERVER_PORT PATH\n\
             exec sh -c \"$4\"\n",
            machine = node.machine.display(),
            sdk = sdk.display(),
        ),
    );
}

#[test]
fn a_consent_on_this_machine_allows_nothing_on_the_node() {
    let here = machine("node-here");
    let node = machine("node-there");
    let adb_port = super::nobody_listens::nobody_listens();
    let runner_port = super::nobody_listens::nobody_listens();
    reach_the_node(&here, &node, adb_port.port(), runner_port.port());
    opt_in(&here);
    let line = ["run", "wipe.yaml", "--nodes", "nodes.yaml", "--json"];

    let before = node.asked().len();
    let out = here.run(&line);
    let said = object(&out, "run --nodes");
    assert_eq!(said["nodes"][0]["exit"], 1, "{}", text(&out));
    assert_eq!(said["nodes"][0]["cause"], "flow", "{said}");
    let grant = format!("smix sim allow-destructive --device {PHONE}");
    assert!(said.to_string().contains(&grant), "{said}");
    let sent: Vec<String> = node.asked()[before..]
        .iter()
        .filter(|call| call.contains(PHONE))
        .cloned()
        .collect();
    assert_eq!(sent, Vec::<String>::new());

    opt_in(&node);
    let out = here.run(&line);
    let said = object(&out, "run --nodes");
    // it went on to a runner nobody serves
    assert_eq!(said["nodes"][0]["exit"], 6, "{}", text(&out));
    assert!(!said.to_string().contains(&grant), "{said}");
}
