//! `smix status` answers what `session state`, `runner list`, `runner
//! list-sessions`, `lease list` and `lease owner` each answered a part of.
//!
//! Who answers for a device used to be an exit code of `lease owner` (3
//! nobody, 4 somebody else's scope), so a script could not tell "nobody
//! booted it" from "the command failed" without a table of codes. It is a
//! field now (`owner`: `smix`, `claim`, `scope`, or null for nobody), and
//! the exit code says only whether the command ran. Every
//! ledger here is written into a machine directory of the test's own, with
//! identifiers of a made-up shape; `xcrun`, `adb`, `lsof` and `pgrep` are
//! stand-ins that find nothing, so no device of this host is listed and
//! none is asked anything.

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};

use super::status_spawns_nothing_per_process::{empty_sdk, quiet};

const BOOTED: &str = "00000000-0000-4000-8000-00000000C1A1";
const NO_LEDGER: &str = "emulator-5988";
const IN_A_SCOPE: &str = "emulator-5996";
const OLD_AND_LEFT: &str = "00000000-0000-4000-8000-00000000C1A3";
const LEFT_TODAY: &str = "00000000-0000-4000-8000-00000000C1A4";
const OLD_AND_HELD: &str = "00000000-0000-4000-8000-00000000C1A5";
const DEAD_RUNNER: &str = "emulator-5994";
const LIVE_RUNNER: &str = "emulator-5992";
const HELD_DEAD_RUNNER: &str = "emulator-5990";
const MIXED_RUNNERS: &str = "emulator-5986";

const LONG_AGO: &str = "2020-01-01T00:00:00+00:00";

pub(super) struct Machine {
    root: tempfile::TempDir,
}

impl Machine {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().expect("a machine directory");
        for dir in ["machine/leases", "home", "cwd/nested"] {
            std::fs::create_dir_all(root.path().join(dir)).expect("create");
        }
        Self { root }
    }

    pub(super) fn ledger_path(&self, id: &str) -> PathBuf {
        self.root
            .path()
            .join("machine/leases")
            .join(format!("{id}.json"))
    }

    fn write(&self, id: &str, holder: &Value, heartbeat: &str, resources: Value) {
        let ledger = json!({
            "deviceId": id,
            "holder": holder,
            "acquiredAt": heartbeat,
            "heartbeatAt": heartbeat,
            "resources": resources,
        });
        std::fs::write(
            self.ledger_path(id),
            serde_json::to_vec_pretty(&ledger).expect("json"),
        )
        .expect("write a ledger");
    }

    pub(super) fn smix(&self, args: &[&str]) -> Output {
        let at = |d: &str| self.root.path().join(d);
        let log = at("spawned.log");
        let tools = quiet(self.root.path(), &log, &["xcrun", "lsof", "pgrep"]);
        let sdk = empty_sdk(self.root.path(), &log);
        let path = format!(
            "{}:{}",
            tools.display(),
            std::env::var("PATH").expect("a PATH")
        );
        Command::new(env!("CARGO_BIN_EXE_smix"))
            .args(args)
            .current_dir(at("cwd/nested"))
            .env("HOME", at("home"))
            .env("PATH", path)
            .env("ANDROID_HOME", sdk)
            .env_remove("ANDROID_SDK_ROOT")
            .env("SMIX_MACHINE_DIR", at("machine"))
            .env_remove("SMIX_RUNNER_PORT")
            .env_remove("SMIX_LEASE_HOLDER")
            .env_remove("SMIX_OWNER")
            .env_remove("SMIX_HOST")
            .output()
            .expect("run smix")
    }

    /// What `smix <args>` printed, parsed, after it exited 0.
    fn json(&self, args: &[&str]) -> Value {
        let out = self.smix(args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            out.status.code(),
            Some(0),
            "smix {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_str(&stdout)
            .unwrap_or_else(|e| panic!("smix {} is not JSON ({e}): {stdout}", args.join(" ")))
    }
}

/// A holder no process answers for: the pid of a child that has exited,
/// with a start time no process has.
fn gone() -> Value {
    let mut child = Command::new("true").spawn().expect("spawn true");
    let pid = child.id();
    child.wait().expect("reap");
    json!({ "pid": pid, "startedAt": "Thu Jan  1 00:00:00 1970", "cmd": "smix run left.yaml" })
}

/// This test process, as a ledger names a holder: alive for as long as
/// the test runs.
fn alive() -> Value {
    serde_json::to_value(smix_lease::store::identify_self()).expect("an identity")
}

/// The one row `status --device <id> --json` prints.
fn row_of(m: &Machine, id: &str) -> Value {
    let said = m.json(&["status", "--device", id, "--json"]);
    let devices = said["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("status --device has no `devices` array: {said}"));
    assert_eq!(devices.len(), 1, "status --device {id}: {said}");
    assert_eq!(devices[0]["id"], id, "{said}");
    devices[0].clone()
}

fn ids(said: &Value) -> Vec<&str> {
    said["devices"]
        .as_array()
        .unwrap_or_else(|| panic!("no `devices` array: {said}"))
        .iter()
        .map(|d| d["id"].as_str().expect("a row has an id"))
        .collect()
}

#[test]
fn status_json_is_one_object_with_the_devices_in_it() {
    let m = Machine::new();
    m.write(BOOTED, &alive(), LONG_AGO, json!([]));
    let out = m.smix(&["status", "--json"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let said: Value =
        serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("not JSON ({e}): {stdout}"));
    assert!(
        said.is_object(),
        "`status --json` printed an array, not an object: {said}"
    );
    assert!(said["devices"].is_array(), "no `devices` array: {said}");
    assert_eq!(said["ok"], true, "`ok` is not beside `devices`: {said}");
    assert!(said["runners"].is_array(), "no `runners` array: {said}");
    assert!(said["hidden"].is_u64(), "no `hidden` count: {said}");
    assert_eq!(ids(&said), [BOOTED]);
}

#[test]
fn one_device_says_who_answers_for_it_who_holds_it_and_its_runner() {
    let m = Machine::new();
    // nothing listens on port 1, so the runner the ledger names is asked and does not answer
    m.write(
        BOOTED,
        &alive(),
        LONG_AGO,
        json!([
            { "kind": "booted", "byUs": true },
            { "kind": "runner", "port": 1, "proc": gone() },
        ]),
    );
    let row = row_of(&m, BOOTED);
    // the runner was asked and gave nothing: no sessions, and why
    assert_eq!(row["sessions"], Value::Null, "{row}");
    let unread = row["sessionsUnread"]
        .as_str()
        .unwrap_or_else(|| panic!("the runner on :1 was never asked: {row}"));
    assert!(
        unread.contains("the runner on :1 gave no sessions"),
        "{unread}"
    );
    assert_eq!(row["owner"], "smix", "{row}");
    assert_eq!(row["holder"]["alive"], true, "{row}");
    assert_eq!(row["runnerPorts"], json!([1]), "{row}");
    assert_eq!(row["kind"], "simulator", "{row}");
}

/// 26 `lease owner` exited 3 for a device with no ledger.
#[test]
fn a_device_nobody_booted_has_no_owner_and_the_command_succeeds() {
    let m = Machine::new();
    let row = row_of(&m, NO_LEDGER);
    assert_eq!(row["owner"], Value::Null, "{row}");
    assert_eq!(row["holder"], Value::Null, "{row}");
    assert_eq!(row["running"], false, "{row}");
}

/// 26 `lease owner` exited 4 for a device in a scope somebody else holds.
#[test]
fn a_device_in_somebody_else_s_scope_is_answered_with_exit_0() {
    let m = Machine::new();
    for args in [
        &["lease", "scope", "theirs", "--device", IN_A_SCOPE][..],
        &["lease", "acquire", "--scope", "theirs", "--holder", "other"][..],
    ] {
        let out = m.smix(args);
        assert!(
            out.status.success(),
            "smix {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let scope = m.json(&["lease", "status", "--scope", "theirs", "--json"]);
    assert_eq!(
        scope["holder"]["holder"], "other",
        "the scope is not held, so this is not the case 26 answered with 4: {scope}"
    );
    let row = row_of(&m, IN_A_SCOPE);
    assert_eq!(row["owner"], "scope", "{row}");
    let why = row["ownerWhy"].as_str().expect("the scope and its holder");
    assert!(why.contains("theirs") && why.contains("other"), "{why}");
    assert_eq!(row["kind"], "emulator", "{row}");
}

#[test]
fn a_row_long_left_is_counted_not_listed_until_all_is_asked() {
    let m = Machine::new();
    let today = chrono::Utc::now().to_rfc3339();
    m.write(OLD_AND_LEFT, &gone(), LONG_AGO, json!([]));
    m.write(LEFT_TODAY, &gone(), &today, json!([]));
    m.write(OLD_AND_HELD, &alive(), LONG_AGO, json!([]));

    let said = m.json(&["status", "--json"]);
    let mut shown = ids(&said);
    shown.sort_unstable();
    assert_eq!(
        shown,
        [LEFT_TODAY, OLD_AND_HELD],
        "only the row whose device is off, whose holder left and which is past the keep period is hidden: {said}"
    );
    assert_eq!(said["hidden"], 1, "{said}");

    let all = m.json(&["status", "--all", "--json"]);
    assert_eq!(ids(&all).len(), 3, "{all}");
    assert!(ids(&all).contains(&OLD_AND_LEFT), "{all}");
    assert_eq!(all["hidden"], 0, "{all}");

    let text = m.smix(&["status"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains("1 row hidden") && text.contains("smix status --all"),
        "the text does not say a row is hidden and how to list it:\n{text}"
    );
    assert!(!text.contains(OLD_AND_LEFT), "{text}");
}

/// 26 `lease owner` printed when a device was claimed.
#[test]
fn a_claimed_device_says_when_it_was_claimed() {
    let m = Machine::new();
    m.write(
        BOOTED,
        &alive(),
        LONG_AGO,
        json!([{ "kind": "claimed", "at": "2026-12-01T00:00:00+00:00", "reason": "mine" }]),
    );
    let row = row_of(&m, BOOTED);
    assert_eq!(row["owner"], "claim", "{row}");
    assert_eq!(row["claimedAt"], "2026-12-01T00:00:00+00:00", "{row}");
    let text = m.smix(&["status", "--device", BOOTED]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains("answered for by a claim made at 2026-12-01T00:00:00+00:00"),
        "{text}"
    );
}

/// A runner row that is only a ledger's word goes with its device's row:
/// counted out of the default view with it, listed with it by `--all`.
#[test]
fn a_runner_only_a_ledger_names_is_listed_with_its_device() {
    let m = Machine::new();
    let runner = json!([{ "kind": "runner", "port": 1, "proc": gone() }]);
    m.write(OLD_AND_LEFT, &gone(), LONG_AGO, runner.clone());
    m.write(OLD_AND_HELD, &alive(), LONG_AGO, runner);
    let of = |said: &Value| -> Vec<String> {
        said["runners"]
            .as_array()
            .expect("a runners array")
            .iter()
            .map(|r| format!("{} {}", r["deviceId"].as_str().expect("an id"), r["seen"]))
            .collect()
    };
    let said = m.json(&["status", "--json"]);
    assert_eq!(
        of(&said),
        [format!("{OLD_AND_HELD} \"ledger-only\"")],
        "{said}"
    );
    assert_eq!(said["hidden"], 1, "`hidden` counts device rows: {said}");
    let all = m.json(&["status", "--all", "--json"]);
    assert_eq!(of(&all).len(), 2, "{all}");
    assert_eq!(all["hidden"], 0, "{all}");
}

/// 26 `runner list` listed a checkout ledger it could not read and exited
/// 1: a ledger left out is a device a reader would take as free.
#[test]
fn a_checkout_ledger_that_cannot_be_read_is_said_and_fails_the_command() {
    let m = Machine::new();
    m.write(BOOTED, &alive(), LONG_AGO, json!([]));
    let checkout = m.root.path().join("cwd/.smix/leases");
    std::fs::create_dir_all(&checkout).expect("create");
    std::fs::write(checkout.join(format!("{OLD_AND_LEFT}.json")), "{not json").expect("write");

    let out = m.smix(&["status", "--json"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    let said: Value = serde_json::from_slice(&out.stdout).expect("json");
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(ids(&said), [BOOTED], "the readable ledger is still listed");
    let named: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("error: ") && l.contains(OLD_AND_LEFT))
        .collect();
    assert_eq!(named.len(), 1, "{stderr}");
    assert!(
        named[0].contains(".smix/leases") && named[0].contains("malformed"),
        "{stderr}"
    );
}

/// 26 `runner list --prune` deleted the runner rows whose recorded
/// process had ended. `lease prune` reports and deletes the same rows,
/// except in a ledger whose holder is alive: that one is its holder's.
#[test]
fn lease_prune_dry_run_reports_the_runner_rows_whose_process_ended() {
    let m = Machine::new();
    let runner = |serial: &str, proc: Value| {
        json!([
            { "kind": "booted", "byUs": true },
            { "kind": "androidRunner", "port": 28094, "serial": serial, "proc": proc },
        ])
    };
    // one ended and one running in the same ledger: only the ended one goes
    m.write(
        MIXED_RUNNERS,
        &gone(),
        LONG_AGO,
        json!([
            { "kind": "booted", "byUs": true },
            { "kind": "androidRunner", "port": 28096, "serial": MIXED_RUNNERS, "proc": gone() },
            { "kind": "androidRunner", "port": 28097, "serial": MIXED_RUNNERS, "proc": alive() },
        ]),
    );
    m.write(DEAD_RUNNER, &gone(), LONG_AGO, runner(DEAD_RUNNER, gone()));
    m.write(LIVE_RUNNER, &gone(), LONG_AGO, runner(LIVE_RUNNER, alive()));
    m.write(
        HELD_DEAD_RUNNER,
        &alive(),
        LONG_AGO,
        runner(HELD_DEAD_RUNNER, gone()),
    );
    let before = std::fs::read(m.ledger_path(DEAD_RUNNER)).expect("read");

    let out = m.smix(&["lease", "prune", "--dry-run"]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let going: Vec<&str> = said
        .lines()
        .filter(|l| l.contains("runner row on") && l.ends_with("removing"))
        .collect();
    assert_eq!(
        going.len(),
        2,
        "exactly the runner rows whose process ended and whose ledger nobody holds are reported:\n{said}"
    );
    assert!(
        going
            .iter()
            .any(|l| l.contains(DEAD_RUNNER) && l.contains(":28094")),
        "{said}"
    );
    assert!(
        going
            .iter()
            .any(|l| l.contains(MIXED_RUNNERS) && l.contains(":28096")),
        "{said}"
    );
    assert!(said.contains("2 runner row(s) would be removed"), "{said}");
    assert!(
        said.lines().any(|l| l.contains(HELD_DEAD_RUNNER)
            && l.contains("runner row on")
            && l.ends_with("kept")),
        "the ended runner in a ledger somebody holds is not said to be kept:\n{said}"
    );
    assert_eq!(
        std::fs::read(m.ledger_path(DEAD_RUNNER)).expect("read"),
        before,
        "--dry-run wrote the ledger"
    );

    let out = m.smix(&["lease", "prune"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("2 runner row(s) removed"), "{said}");
    // `None` when the whole ledger went
    let kinds = |id: &str| -> Option<Vec<String>> {
        let ledger: Value =
            serde_json::from_slice(&std::fs::read(m.ledger_path(id)).ok()?).expect("json");
        Some(
            ledger["resources"]
                .as_array()
                .expect("resources")
                .iter()
                .map(|r| match r["port"].as_u64() {
                    Some(port) => format!("{}:{port}", r["kind"].as_str().expect("kind")),
                    None => r["kind"].as_str().expect("kind").to_string(),
                })
                .collect(),
        )
    };
    // adb lists no emulator, so the device is off and nothing of the
    // ledger is left to keep
    assert_eq!(
        kinds(DEAD_RUNNER),
        None,
        "a ledger whose holder and runner ended and whose device is off was kept"
    );
    assert_eq!(
        kinds(MIXED_RUNNERS),
        Some(vec![
            "booted".to_string(),
            "androidRunner:28097".to_string()
        ]),
        "the ended runner's row goes and the running one's stays"
    );
    let both = Some(vec![
        "booted".to_string(),
        "androidRunner:28094".to_string(),
    ]);
    assert_eq!(
        kinds(LIVE_RUNNER),
        both,
        "a runner whose process is alive lost its row"
    );
    assert_eq!(
        kinds(HELD_DEAD_RUNNER),
        both,
        "a ledger whose holder is alive was written by prune"
    );
}
