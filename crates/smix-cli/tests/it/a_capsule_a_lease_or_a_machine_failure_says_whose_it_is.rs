//! A failed scope, ledger-fence or `bench` command says whose failure it
//! is: a name or a file the caller gave is the caller's, a file of the
//! machine that does not read or write is the host's, a measurement that
//! regressed is smix's own.

use crate::scratch::scratch;
use std::path::Path;
use std::process::Command;

struct Row {
    name: &'static str,
    /// Prepares the machine directory and returns the words after `smix`.
    arrange: fn(&Path) -> Vec<String>,
    /// Whether the command finds a home for the machine's files.
    home: bool,
    cause: &'static str,
    /// The sentence, from the paths the row made.
    says: fn(&Path) -> String,
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_string()).collect()
}

fn put(path: &Path, content: &str) -> String {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
    std::fs::write(path, content).expect("a file is written");
    path.to_str().expect("a utf-8 path").to_string()
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// What the system says of making a directory below a plain file.
fn not_a_directory(file: &Path) -> String {
    std::fs::create_dir_all(file.join("x"))
        .expect_err("no directory below a file")
        .to_string()
}

/// What the JSON parser says of a lone `{`.
fn unparsed() -> String {
    serde_json::from_str::<serde_json::Value>("{")
        .expect_err("not an object")
        .to_string()
}

/// A device name no emulator of this machine has, unique to the run.
fn emulator() -> String {
    format!("emulator-{}", 20_000 + 2 * (std::process::id() % 5_000))
}

fn bench(m: &Path, current: &str, baseline: &str) -> Vec<String> {
    let current = put(&m.join("current.json"), current);
    let baseline = put(&m.join("baseline.json"), baseline);
    let mut w = words(&["bench", "--current-file"]);
    w.extend([current, "--baseline-file".into(), baseline]);
    w
}

const RULE: &str = "use letters, digits, '-', '_' and '.', not starting with '.'";

const ROWS: [Row; 12] = [
    Row {
        name: "a scope name no file can have",
        arrange: |_| words(&["lease", "scope", "bad/name", "--remove"]),
        home: true,
        cause: "flow",
        says: |_| format!("scope name \"bad/name\": {RULE}"),
    },
    Row {
        name: "a scope nobody declared",
        arrange: |_| words(&["lease", "release", "--scope", "typo", "--holder", "a"]),
        home: true,
        cause: "flow",
        says: |_| {
            "no scope typo is declared (this machine has no other); \
             `smix lease scope typo --device <device>` declares it"
                .into()
        },
    },
    Row {
        name: "removing a scope that is not there",
        arrange: |_| words(&["lease", "scope", "typo", "--remove"]),
        home: true,
        cause: "flow",
        says: |_| "no scope typo on this machine".into(),
    },
    Row {
        name: "a scope's file that does not parse",
        arrange: |m| {
            put(&m.join("scopes/s.json"), "{");
            words(&["lease", "release", "--scope", "s", "--holder", "a"])
        },
        home: true,
        cause: "host",
        says: |m| format!("{}: {}", shown(&m.join("scopes/s.json")), unparsed()),
    },
    Row {
        name: "a scope directory that cannot be made",
        arrange: |m| {
            put(&m.join("scopes"), "a file where the directory goes");
            words(&["lease", "scope", "s", "--device", "dev-1"])
        },
        home: true,
        cause: "host",
        says: |m| {
            let scopes = m.join("scopes");
            let made = std::fs::create_dir_all(&scopes).expect_err("a file is in the way");
            format!("{}: {made}", shown(&scopes))
        },
    },
    Row {
        name: "no home for the scopes",
        arrange: |_| words(&["lease", "release", "--scope", "s", "--holder", "a"]),
        home: false,
        cause: "host",
        says: |_| "no home for this machine's scopes: set XDG_DATA_HOME or HOME".into(),
    },
    Row {
        name: "a holder's process that is not running",
        arrange: |_| {
            words(&[
                "lease",
                "acquire",
                "--scope",
                "s",
                "--holder",
                "a",
                "--pid",
                "4000000000",
            ])
        },
        home: true,
        cause: "flow",
        says: |_| "--pid 4000000000: no such process".into(),
    },
    Row {
        name: "a running device nobody booted or claimed",
        arrange: |m| {
            let flow = put(
                &m.join("flow.yaml"),
                "appId: smix.fence\n---\n- launchApp\n",
            );
            let mut w = words(&["run", &flow, "--device"]);
            w.push(emulator());
            w
        },
        home: true,
        cause: "flow",
        says: |_| smix_capsule::device_fence::unanswered_message(&emulator()),
    },
    Row {
        name: "a running device whose ledger does not parse",
        arrange: |m| {
            put(&m.join(format!("leases/{}.json", emulator())), "{");
            let flow = put(
                &m.join("flow.yaml"),
                "appId: smix.fence\n---\n- launchApp\n",
            );
            let mut w = words(&["run", &flow, "--device"]);
            w.push(emulator());
            w
        },
        home: true,
        cause: "host",
        says: |m| {
            let ledger = m.join(format!("leases/{}.json", emulator()));
            format!(
                "the device ledger could not be read: {}",
                ledger_unread(&ledger)
            )
        },
    },
    Row {
        name: "a current measurement that is not there",
        arrange: |m| {
            let missing = m.join("no-current.json");
            words(&["bench", "--current-file", missing.to_str().unwrap()])
        },
        home: true,
        cause: "flow",
        says: |m| {
            let missing = m.join("no-current.json");
            let e = std::fs::read(&missing).expect_err("not there");
            format!("read {}: {e}", shown(&missing))
        },
    },
    Row {
        name: "a baseline that cannot be written",
        arrange: |m| {
            let current = put(&m.join("current.json"), r#"{"metrics":{"a":1.0}}"#);
            let file = put(&m.join("plain"), "a file");
            let mut w = words(&["bench", "--update-baseline", "--current-file"]);
            w.extend([
                current,
                "--baseline-file".into(),
                format!("{file}/x/b.json"),
            ]);
            w
        },
        home: true,
        cause: "host",
        says: |m| {
            let plain = m.join("plain");
            format!("mkdir {}/x: {}", shown(&plain), not_a_directory(&plain))
        },
    },
    Row {
        name: "a metric that got slower",
        arrange: |m| {
            bench(
                m,
                r#"{"metrics":{"a":200.0}}"#,
                r#"{"metrics":{"a":100.0}}"#,
            )
        },
        home: true,
        cause: "smix",
        says: |_| "smix bench: 1 metric(s) regressed beyond 5%".into(),
    },
];

/// What the ledger store says of a ledger file holding a lone `{`.
fn ledger_unread(ledger: &Path) -> String {
    let dir = smix_lease::store::LeaseDir::at(ledger.parent().expect("a parent"));
    let device = ledger.file_stem().and_then(|s| s.to_str()).expect("a name");
    smix_lease::store::read(&dir, device)
        .expect_err("a ledger that does not parse")
        .to_string()
}

fn failed(row: &Row) -> serde_json::Value {
    let dir = scratch("small-whose");
    let m = dir.join("machine");
    std::fs::create_dir(&m).expect("a machine directory");
    let mut smix = Command::new(env!("CARGO_BIN_EXE_smix"));
    smix.args((row.arrange)(&m))
        .arg("--json")
        .env_remove("SMIX_LEASE_HOLDER")
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT")
        .env("SMIX_SIMS_JSON", m.join("sims.json"));
    if row.home {
        smix.env("SMIX_MACHINE_DIR", &m);
    } else {
        smix.env_remove("SMIX_MACHINE_DIR")
            .env_remove("XDG_DATA_HOME")
            .env_remove("HOME");
    }
    let out = smix.output().expect("smix runs");
    let stdout = String::from_utf8(out.stdout).expect("utf-8");
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}: {stdout}\n{}",
        row.name,
        String::from_utf8_lossy(&out.stderr)
    );
    let failure: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("{}: stdout is not one object ({e}): {stdout}", row.name));
    assert_eq!(failure["ok"], false, "{}: {failure}", row.name);
    let says = (row.says)(&m);
    // a run's own object carries the words under `error`; bench's object
    // is the measurement read, and its sentence is on stderr alone
    match failure["message"].as_str().or(failure["error"].as_str()) {
        Some(message) => assert_eq!(message, says, "{}: {failure}", row.name),
        None => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                failure["regressed"] == true && stderr.lines().any(|l| l.ends_with(&says)),
                "{}: {failure}\n{stderr}",
                row.name
            );
        }
    }
    failure
}

#[test]
fn a_scope_a_fence_or_a_bench_failure_says_whose_it_is() {
    let mut driven = 0;
    for row in &ROWS {
        let failure = failed(row);
        assert_eq!(failure["cause"], row.cause, "{}: {failure}", row.name);
        driven += 1;
    }
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 12);
}
