//! A `run` that fails before a flow starts says whose failure it is: the
//! roster and the flow paths are the caller's writing, a machine that
//! cannot be reached and a registry that does not read are the host's.

use crate::scratch::scratch;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const ROSTER: &str = "nodes:\n  - name: far\n    host: 192.0.2.1\n    repo: /repo\n    \
                      devices: [{ device: sim-1, platform: ios }]\n";

struct Row {
    name: &'static str,
    /// What the row puts in its directory and the words after `run`.
    arrange: fn(&Path) -> Vec<String>,
    /// A directory of tools put first on `PATH`, or `PATH` emptied.
    path: Tools,
    cause: &'static str,
    /// What the failure's message starts with.
    says: &'static str,
}

enum Tools {
    Unchanged,
    /// An `ssh` that fails the way one that cannot reach its host does.
    SshThatCannotConnect,
    None,
}

fn write(dir: &Path, name: &str, content: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, content).expect("a file is written");
    path.to_str().expect("a utf-8 path").to_string()
}

fn flow(dir: &Path) -> String {
    write(dir, "flow.yaml", "appId: smix.run.test\n---\n- launchApp\n")
}

fn across(dir: &Path, roster: &str) -> Vec<String> {
    vec![
        flow(dir),
        "--nodes".into(),
        write(dir, "nodes.yaml", roster),
    ]
}

const ROWS: [Row; 8] = [
    Row {
        name: "a roster that is not there",
        arrange: |dir| {
            let missing = dir.join("no-roster.yaml");
            vec![
                flow(dir),
                "--nodes".into(),
                missing.to_str().unwrap().into(),
            ]
        },
        path: Tools::Unchanged,
        cause: "flow",
        says: "read ",
    },
    Row {
        name: "a roster with no nodes",
        arrange: |dir| across(dir, "nodes: []\n"),
        path: Tools::Unchanged,
        cause: "flow",
        says: "nodes yaml lists no nodes",
    },
    Row {
        name: "a flow that is not on this machine",
        arrange: |dir| {
            let missing = dir.join("no-flow.yaml");
            let roster = write(dir, "nodes.yaml", ROSTER);
            vec![missing.to_str().unwrap().into(), "--nodes".into(), roster]
        },
        path: Tools::Unchanged,
        cause: "flow",
        says: "flow not found locally: ",
    },
    Row {
        name: "a node ssh cannot reach",
        arrange: |dir| across(dir, ROSTER),
        path: Tools::SshThatCannotConnect,
        cause: "host",
        says: "node 'far' failed the readiness gate (stale or unreachable): ",
    },
    Row {
        name: "no ssh on this machine",
        arrange: |dir| across(dir, ROSTER),
        path: Tools::None,
        cause: "host",
        says: "spawning ssh for node 'far': ",
    },
    Row {
        name: "a registry that does not read, asked for the default device",
        arrange: |dir| vec![flow(dir)],
        path: Tools::Unchanged,
        cause: "host",
        says: "the device ",
    },
    Row {
        name: "a registry that does not read, asked for a device by name",
        arrange: |dir| vec![flow(dir), "--device".into(), "no-such-alias".into()],
        path: Tools::Unchanged,
        cause: "host",
        says: "the device registry ",
    },
    Row {
        name: "a device nobody registered",
        arrange: |dir| {
            write(dir, "sims.json", r#"{"sims":{}}"#);
            vec![flow(dir), "--device".into(), "no-such-alias".into()]
        },
        path: Tools::Unchanged,
        cause: "flow",
        says: "",
    },
];

fn failed(row: &Row) -> serde_json::Value {
    let dir = scratch("run-whose");
    let words = (row.arrange)(&dir);
    let registry = dir.join("sims.json");
    if !registry.exists() {
        write(&dir, "sims.json", "not a registry");
    }
    let mut smix = super::the_smix_binary::smix();
    smix.arg("run")
        .args(&words)
        .arg("--json")
        .env("SMIX_MACHINE_DIR", dir.join("machine"))
        .env("SMIX_SIMS_JSON", registry)
        .env_remove("SMIX_DEVICE")
        .env_remove("SMIX_RUNNER_PORT");
    let runner = super::nobody_listens::nobody_listens();
    if !words.iter().any(|word| word == "--nodes") {
        smix.args(["--runner-port", &*runner]);
    }
    let tools = dir.join("tools");
    std::fs::create_dir(&tools).expect("a directory for tools");
    match row.path {
        Tools::Unchanged => {}
        Tools::SshThatCannotConnect => {
            let ssh = tools.join("ssh");
            std::fs::write(&ssh, "#!/bin/sh\necho 'no route to host' >&2\nexit 255\n")
                .expect("a fake ssh");
            std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755))
                .expect("it can run");
            let rest = super::xcrun_stand_in::host_path();
            smix.env("PATH", format!("{}:{rest}", tools.display()));
        }
        Tools::None => {
            smix.env("PATH", &tools);
        }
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
    serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("{}: stdout is not one object ({e}): {stdout}", row.name))
}

#[test]
fn a_run_that_never_starts_a_flow_says_whose_failure_it_is() {
    let mut driven = 0;
    for row in &ROWS {
        let failure = failed(row);
        assert_eq!(failure["ok"], false, "{}: {failure}", row.name);
        // a flow's own object carries the words under `error`
        let message = failure["message"]
            .as_str()
            .or(failure["error"].as_str())
            .unwrap_or_else(|| panic!("{}: no words in {failure}", row.name));
        assert!(
            message.starts_with(row.says),
            "{}: said {message:?}",
            row.name
        );
        assert_eq!(
            failure["cause"], row.cause,
            "{}: whose failure {message:?} is",
            row.name
        );
        driven += 1;
    }
    assert_eq!(driven, ROWS.len());
    assert_eq!(driven, 8);
}
