//! A command that changes what this machine holds reads it back.
//!
//! `lease acquire` printed `held by` once it had written the scope's file,
//! `runner down` printed `closed` once it had signalled, and `lease prune`
//! counted what it had asked to delete. Each now reads the ledger, the
//! scope's file, the port or the directory again after it acted, and its
//! result says whether what it read is what was asked for. Every ledger
//! here is written into a machine directory of the test's own, with
//! identifiers of a made-up shape, and nothing is asked of a device.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::every_command_answers_in_json::{EMULATOR, host_tools};
use serde_json::{Value, json};
use smix_lease::store::LeaseDir;
use smix_lease::{ProcIdentity, Resource};
use std::path::Path;
use std::process::Command;

#[allow(
    dead_code,
    reason = "the binary prints through each constant; this reads the rows"
)]
#[path = "../../src/outcome/changes.rs"]
mod changes;

const RESULT_KEYS: [&str; 7] = ["after", "before", "device", "ok", "verb", "verified", "why"];

const LEFT_BEHIND: &str = "0C0C0C0C-1111-2222-3333-555555555555";

/// The result `command` printed with `--json`, having exited 0: the seven
/// fields of a result and, beside them, exactly `own`.
fn result_with(mut command: Command, verb: &str, own: &[&str]) -> Value {
    let out = command
        .arg("--json")
        .env_remove("SMIX_RUNNER_PORT")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_OWNER")
        .output()
        .expect("smix runs");
    let what = format!("smix {verb} --json");
    assert_eq!(
        out.status.code(),
        Some(0),
        "`{what}` did what it was asked and did not exit 0: {}",
        text(&out)
    );
    let said = object(&out, &what);
    assert!(
        said.get("verified").is_some(),
        "`{what}` changes state and its result has no `verified`: {said}"
    );
    let mut keys: Vec<&str> = said
        .as_object()
        .expect("checked")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = RESULT_KEYS.iter().chain(own).copied().collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "`{what}`: {said}");
    assert_eq!(said["ok"], true, "`{what}`: {said}");
    assert_eq!(said["verb"], verb, "`{what}`: {said}");
    said
}

fn result(m: &Path, verb: &str, args: &[&str]) -> Value {
    let mut line: Vec<&str> = verb.split(' ').collect();
    line.extend(args);
    result_with(smix(m, &line), verb, &[])
}

fn verified(said: &Value) {
    assert_eq!(said["verified"], true, "{said}");
    assert!(said["why"].is_null(), "{said}");
}

fn a_process_that_has_ended() -> ProcIdentity {
    let mut child = Command::new("true").spawn().expect("spawn true");
    let pid = child.id();
    child.wait().expect("reap");
    ProcIdentity {
        pid,
        started_at: "Thu Jan  1 00:00:00 1970".into(),
        cmd: "smix run left.yaml".into(),
    }
}

/// A scope is a file: what each scope command wrote is read from it again.
#[test]
fn a_scope_command_reads_the_scope_s_file_back() {
    let m = machine("host-scope");
    let declared = result(
        &m,
        "lease scope",
        &[
            "s",
            "--device",
            "emulator-5998",
            "--device",
            "emulator-5996",
            "--require-holder",
        ],
    );
    verified(&declared);
    assert!(declared["device"].is_null(), "{declared}");
    assert_eq!(
        declared["after"],
        json!({ "devices": ["emulator-5998", "emulator-5996"], "requireHolder": true }),
        "{declared}"
    );

    let held = result(
        &m,
        "lease acquire",
        &["--scope", "s", "--holder", "a", "--idle-ms", "90000"],
    );
    verified(&held);
    assert_eq!(held["after"]["holder"], "a", "{held}");
    assert_eq!(held["after"]["idleSecs"], 90, "{held}");
    let on_disk: Value = serde_json::from_slice(
        &std::fs::read(m.join("scopes").join("s.json")).expect("the scope's file"),
    )
    .expect("a scope");
    assert_eq!(on_disk["holder"]["holder"], "a", "{on_disk}");

    let renewed = result(&m, "lease renew", &["--scope", "s", "--holder", "a"]);
    verified(&renewed);
    assert_eq!(renewed["after"]["holder"], "a", "{renewed}");

    let released = result(&m, "lease release", &["--scope", "s", "--holder", "a"]);
    verified(&released);
    assert_eq!(
        released["after"],
        json!({ "holder": null, "queued": false }),
        "{released}"
    );

    let removed = result(&m, "lease scope", &["s", "--remove"]);
    verified(&removed);
    assert_eq!(removed["after"], json!({ "declared": false }), "{removed}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A claim is a row of the device's ledger, and so is its release.
#[test]
fn a_claim_and_its_release_are_read_from_the_ledger() {
    let m = machine("host-claim");
    let bin = tempfile::tempdir().expect("a temp dir is available in tests");
    let (path, sdk) = host_tools(bin.path());
    let on_device = |verb: &str, more: &[&str]| {
        let mut line: Vec<&str> = verb.split(' ').collect();
        line.extend(["--device", EMULATOR]);
        line.extend(more);
        let mut c = smix(&m, &line);
        c.env("PATH", &path)
            .env("ANDROID_HOME", &sdk)
            .env_remove("ANDROID_SDK_ROOT")
            .env("HOME", &m)
            .current_dir(bin.path());
        result_with(c, verb, &[])
    };
    let device = json!({ "id": EMULATOR, "kind": "emulator" });

    let claimed = on_device("lease claim", &["--reason", "borrowed for a test"]);
    verified(&claimed);
    assert_eq!(claimed["device"], device, "{claimed}");
    assert_eq!(
        claimed["after"],
        json!({ "claimed": true, "reason": "borrowed for a test" }),
        "{claimed}"
    );
    let ledger = m.join("leases").join(format!("{EMULATOR}.json"));
    let on_disk = std::fs::read_to_string(&ledger).expect("the device's ledger");
    assert!(on_disk.contains("borrowed for a test"), "{on_disk}");

    let released = on_device("lease release", &[]);
    verified(&released);
    assert_eq!(released["device"], device, "{released}");
    assert_eq!(released["after"], json!({ "claimed": false }), "{released}");

    let stopped = on_device("record stop", &[]);
    verified(&stopped);
    assert_eq!(stopped["device"], device, "{stopped}");
    assert_eq!(stopped["after"], json!({ "recording": false }), "{stopped}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A ledger whose holder ended with nothing left running is deleted, and
/// the directory is listed again to see that it went.
#[test]
fn prune_lists_the_ledgers_again_after_deleting() {
    let m = machine("host-prune");
    let leases = LeaseDir::at(m.join("leases"));
    let ended = a_process_that_has_ended();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral")
        .local_addr()
        .expect("addr")
        .port();
    smix_lease::store::add_resource(
        &leases,
        LEFT_BEHIND,
        Resource::Runner {
            port,
            proc: ended.clone(),
            bundle: None,
            log: None,
        },
    )
    .expect("record a runner");
    smix_lease::store::set_holder(&leases, LEFT_BEHIND, ended).expect("name its holder");
    let file = m.join("leases").join(format!("{LEFT_BEHIND}.json"));

    let rehearsed = result(&m, "lease prune", &["--dry-run"]);
    assert_eq!(rehearsed["verified"], false, "{rehearsed}");
    let why = rehearsed["why"].as_str().expect("a reason");
    assert!(why.contains("--dry-run"), "{why}");
    assert!(file.exists(), "a rehearsal deleted {}", file.display());

    let pruned = result(&m, "lease prune", &[]);
    verified(&pruned);
    assert!(pruned["device"].is_null(), "{pruned}");
    assert_eq!(
        pruned["after"],
        json!({ "removed": [LEFT_BEHIND], "stillThere": [] }),
        "{pruned}"
    );
    assert!(!file.exists(), "{} is still there", file.display());
    std::fs::remove_dir_all(&m).unwrap();
}

/// A checkout's ledger folded into the machine's is read from the
/// machine's directory afterwards.
#[test]
fn migrate_reads_the_moved_ledgers_from_the_machine_s_directory() {
    let m = machine("host-migrate");
    let checkout = m.join("checkout");
    let from = LeaseDir::at(checkout.join(".smix").join("leases"));
    smix_lease::store::add_resource(&from, LEFT_BEHIND, Resource::Booted { by_us: true })
        .expect("write a ledger");
    let machine_dir = m.join("machine");
    std::fs::create_dir(&machine_dir).expect("the temp dir is writable");
    let mut c = smix(
        &machine_dir,
        &[
            "lease",
            "migrate",
            "--from",
            checkout.to_str().expect("utf-8"),
        ],
    );
    c.env("HOME", &machine_dir)
        .env_remove("SMIX_SIMS_JSON")
        .current_dir(&m);
    let moved = result_with(c, "lease migrate", &[]);
    verified(&moved);
    assert!(moved["device"].is_null(), "{moved}");
    assert_eq!(
        moved["after"],
        json!({ "ledgers": [LEFT_BEHIND], "devices": [] }),
        "{moved}"
    );
    assert!(
        machine_dir
            .join("leases")
            .join(format!("{LEFT_BEHIND}.json"))
            .exists(),
        "the ledger is not in the machine's directory"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// A workspace to run a runner command in, and a port nothing listens on.
fn a_workspace(tag: &str) -> (std::path::PathBuf, u16) {
    let m = machine(tag);
    std::fs::create_dir(m.join(".smix")).expect("the temp dir is writable");
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral")
        .local_addr()
        .expect("addr")
        .port();
    (m, port)
}

/// The sources a runner is built from are extracted with a stamp, and the
/// stamp is read from the directory afterwards.
#[test]
fn runner_install_reads_the_stamp_it_wrote() {
    let (m, _) = a_workspace("host-install");
    let tree = m.join("tree");
    let install = || {
        let mut c = smix(
            &m,
            &["runner", "install", "--path", tree.to_str().expect("utf-8")],
        );
        c.env("HOME", &m).current_dir(&m);
        result_with(c, "runner install", &[])
    };
    let mut read = 0;
    // the second finds the tree current and extracts nothing
    for _ in 0..2 {
        let said = install();
        verified(&said);
        assert!(said["device"].is_null(), "{said}");
        let stamp = std::fs::read_to_string(tree.join(".smix-runner-version"))
            .expect("the stamp the install wrote");
        assert_eq!(
            said["after"],
            json!({ "path": tree, "stamp": stamp.trim() }),
            "{said}"
        );
        read += 1;
    }
    assert_eq!(read, 2);
    std::fs::remove_dir_all(&m).unwrap();
}

/// After a runner is taken down, its port is asked and the ledger is read:
/// neither has it.
#[test]
fn runner_down_asks_the_port_and_the_ledger_afterwards() {
    let (m, port) = a_workspace("host-runner-down");
    let port_text = port.to_string();
    let mut c = smix(
        &m,
        &[
            "runner",
            "down",
            "--runner-port",
            &port_text,
            "--include-unrecorded",
        ],
    );
    c.env("HOME", &m).current_dir(&m);
    let said = result_with(c, "runner down", &[]);
    verified(&said);
    assert!(said["device"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        json!({ "port": port, "recorded": false, "answers": false }),
        "{said}"
    );
    std::fs::remove_dir_all(&m).unwrap();
}

/// An owner with nothing recorded has nothing left afterwards either, and
/// a rehearsal says it closed nothing to read.
#[test]
fn cleanup_surveys_the_owner_s_resources_again() {
    let m = machine("host-cleanup");
    let mut c = smix(&m, &["cleanup", "--owner", "task-a"]);
    c.env("HOME", &m);
    let said = result_with(c, "cleanup", &[]);
    verified(&said);
    assert!(said["device"].is_null(), "{said}");
    assert_eq!(
        said["after"],
        json!({ "owner": "task-a", "left": 0 }),
        "{said}"
    );

    let mut c = smix(&m, &["cleanup", "--owner", "task-a", "--dry-run"]);
    c.env("HOME", &m);
    let said = result_with(c, "cleanup", &[]);
    assert_eq!(said["verified"], false, "{said}");
    let why = said["why"].as_str().expect("a reason");
    assert!(why.contains("--dry-run"), "{why}");
    std::fs::remove_dir_all(&m).unwrap();
}

/// A command that only writes a file says the table's reason, and the
/// fields it already printed stay beside the result's.
#[test]
fn a_file_writer_says_the_table_s_reason_beside_its_own_fields() {
    let m = machine("host-file-writer");
    let flow = m.join("clean.yaml");
    std::fs::write(&flow, "appId: com.t\n---\n- tapOn: OK\n- back\n").expect("write a flow");
    let c = smix(&m, &["migrate", flow.to_str().expect("utf-8")]);
    let said = result_with(c, "migrate", &["migrated", "warnings"]);
    assert_eq!(said["verified"], false, "{said}");
    let reason = changes::ALL
        .iter()
        .find(|row| row.verb == "migrate")
        .map(|row| match row.readback {
            changes::Readback::Unread(why) => why,
            changes::Readback::Read | changes::Readback::InPart(_) => {
                panic!("`migrate` is read back")
            }
        })
        .expect("`migrate` is in the table");
    assert_eq!(said["why"], reason, "{said}");
    assert!(said["device"].is_null(), "{said}");
    assert!(
        said["migrated"]
            .as_str()
            .is_some_and(|flow| flow.contains("appId: com.t")),
        "{said}"
    );
    assert_eq!(said["warnings"], json!([]), "{said}");
    std::fs::remove_dir_all(&m).unwrap();
}
