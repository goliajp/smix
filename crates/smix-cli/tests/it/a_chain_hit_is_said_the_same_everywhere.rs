//! How a `fallback:` chain ended is said under one name, from one value, on
//! every surface of `smix run`: the line `--json` prints, `run-summary.json`,
//! each step's record, and the console line; a hit on any layer, a chain no
//! layer of which was there, and a chain a layer's failure ended alike.

use super::a_device_change_is_read_back::Host;
use super::plain_runner::{Answer, Asked, runner};
use serde_json::{Value, json};
use smix_driver::chain::{Ended, FIELD, Hit, listed};
use std::process::Output;

fn node(raw_type: &str, id: Option<&str>, y: f64, children: Vec<Value>) -> Value {
    let (w, h) = if id.is_some() {
        (100.0, 40.0)
    } else {
        (390.0, 844.0)
    };
    json!({
        "rawType": raw_type, "elementTypeRaw": 1, "identifier": id,
        "bounds": { "x": 10.0, "y": y, "w": w, "h": h },
        "enabled": true, "selected": false, "hasFocus": false, "visible": true,
        "children": children,
    })
}

/// A screen holding the buttons named, one under the other.
pub(super) fn screen(ids: &[&str]) -> Answer {
    let children = ids
        .iter()
        .enumerate()
        .map(|(i, id)| node("button", Some(id), 20.0 + 80.0 * i as f64, vec![]))
        .collect();
    Answer::new(
        "200 OK",
        node("application", None, 0.0, children).to_string(),
    )
}

/// An iOS runner whose `/tree` gives `trees` in order, the last from then on,
/// and whose touch route gives `touches` the same way.
pub(super) fn ios_runner(trees: Vec<Answer>, touches: Vec<Answer>) -> (u16, Asked) {
    let health = json!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = json!({ "sessionId": "S1", "activatedOnce": true });
    let mut paths: Vec<(&str, Answer)> = vec![
        ("/health", Answer::new("200 OK", health.to_string())),
        ("/session/open", Answer::new("200 OK", session.to_string())),
        ("/find", Answer::new("200 OK", r#"{"found":true}"#)),
    ];
    paths.extend(touches.into_iter().map(|t| ("/tap-at-norm-coord", t)));
    paths.extend(trees.into_iter().map(|t| ("/tree", t)));
    runner(&paths, Answer::new("200 OK", r#"{"ok":true}"#))
}

/// The runner's word that a touch landed on `id`.
pub(super) fn landed(id: &str) -> Answer {
    let landed = json!({
        "ok": true,
        "chain": [{"identifier": id, "label": "", "frame": {"x": 0.0, "y": 0.0, "w": 1.0, "h": 1.0}}]
    });
    Answer::new("200 OK", landed.to_string())
}

/// `smix run <flow> --json` and `extra` on the runner at `port`.
pub(super) fn run(host: &Host, flow: &str, port: u16, extra: &[&str]) -> Output {
    let path = host.at("flow.yaml");
    std::fs::write(&path, flow).expect("write the flow");
    let port = port.to_string();
    let line = [
        &["run", "--platform", "ios", "--runner-port", &port, "--json"],
        extra,
        &[path.as_str()],
    ]
    .concat();
    host.command(&line)
        .env_remove("SMIX_RUNNER_PORT")
        .output()
        .expect("smix runs")
}

const FLOW_1: &str = "appId: jp.example.app\n---\n\
    - tapOn: { fallback: [{ id: a }, { id: b }] }\n\
    - tapOn: { id: ok }\n\
    - tapOn: { fallback: [{ id: ok }, { id: b }] }\n";
const FLOW_2: &str = "appId: jp.example.app\n---\n\
    - tapOn: { fallback: [{ id: ok }, { id: b }] }\n\
    - tapOn: { fallback: [{ id: x }, { id: y }] }\n";
const FLOW_3: &str = "appId: jp.example.app\n---\n- tapOn: { fallback: [{ id: ok }, { id: b }] }\n";
const NO_CHAIN: &str = "appId: jp.example.app\n---\n- tapOn: { id: ok }\n";

/// `ok` on every screen, and `b` from the fifth read of the tree on: a
/// layer that is not there reads the tree once a pass, so the chain
/// `[a, b]` reads the fifth (`a`) and the sixth (`b`) on its third pass.
fn b_from_the_fifth_read() -> Vec<Answer> {
    let mut trees = vec![screen(&["ok"]); 4];
    trees.push(screen(&["ok", "b"]));
    trees
}

fn hit(step: usize, layer: usize, id: &str, pass: u32) -> (usize, Ended) {
    let selector = smix_selector::describe_selector(&smix_sdk::id(id));
    (
        step,
        Ended::Hit(Hit {
            layer,
            selector,
            pass,
        }),
    )
}

/// The one object on stdout.
pub(super) fn said(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "not one object ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

pub(super) fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Every item of `list` has an `outcome`; how many were walked.
fn outcomes(list: &Value) -> usize {
    let items = list.as_array().expect("a list");
    for item in items {
        assert!(item.get("outcome").is_some(), "{item}");
    }
    items.len()
}

fn summary(dir: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(dir.join("run-summary.json")).expect("run-summary.json");
    serde_json::from_str(&text).expect("json")
}

fn the_line_once(err: &str, ended: &Ended) {
    assert_eq!(
        err.matches(&ended.line()).count(),
        1,
        "{}: {err}",
        ended.line()
    );
}

#[test]
fn a_run_that_passed_lists_each_chain_on_every_surface() {
    let touches = || vec![landed("b"), landed("ok")];
    let host = Host::new("chain-hit-a");
    let (port, _) = ios_runner(b_from_the_fifth_read(), touches());
    let out = run(&host, FLOW_1, port, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let a = said(&out);
    let chains = [hit(1, 1, "b", 3), hit(3, 0, "ok", 1)];
    let expected = listed(&chains);
    assert_eq!(a[FIELD], expected[FIELD], "{a}");
    assert_eq!(a["steps"], json!([]), "{a}");
    assert_eq!(outcomes(&a[FIELD]), 2);

    let host = Host::new("chain-hit-b");
    let dir = tempfile::tempdir().expect("a debug dir");
    let (port, _) = ios_runner(b_from_the_fifth_read(), touches());
    let debug = dir.path().display().to_string();
    let out = run(&host, FLOW_1, port, &["--debug-output", &debug]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let b = said(&out);
    let written = summary(dir.path());
    assert_eq!(b[FIELD], expected[FIELD], "{b}");
    assert_eq!(written[FIELD], expected[FIELD], "{written}");
    assert_eq!(outcomes(&b[FIELD]) + outcomes(&written[FIELD]), 4);
    let steps = written["steps"].as_array().expect("steps");
    assert_eq!(steps[0][FIELD], chains[0].1.fields()[FIELD]);
    assert_eq!(steps[2][FIELD], chains[1].1.fields()[FIELD]);
    assert!(steps[1].get(FIELD).is_none(), "{}", steps[1]);
    let err = stderr(&out);
    for (_, ended) in &chains {
        the_line_once(&err, ended);
    }
}

#[test]
fn a_run_that_failed_lists_the_chain_that_missed_beside_its_failure() {
    let host = Host::new("chain-hit-c");
    let dir = tempfile::tempdir().expect("a debug dir");
    let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
    let debug = dir.path().display().to_string();
    let out = run(&host, FLOW_2, port, &["--debug-output", &debug]);
    assert_ne!(out.status.code(), Some(0), "{}", stderr(&out));
    let c = said(&out);
    assert_eq!(c["runOutcome"], "failure", "{c}");
    assert_eq!(c["failure"]["code"], "ElementNotFound", "{c}");
    let list = c[FIELD].as_array().expect("a list");
    assert_eq!(outcomes(&c[FIELD]), 2, "{c}");
    assert_eq!(
        list[0],
        json!({"step":1,"layer":0,"selector":"{ id=\"ok\" }","pass":1,"outcome":"hit"})
    );
    let missed = &list[1];
    assert!(
        missed["layer"].is_null() && missed["selector"].is_null(),
        "{missed}"
    );
    assert!(missed.get("layer").is_some() && missed.get("selector").is_some());
    let passes = u32::try_from(missed["pass"].as_u64().expect("passes")).expect("u32");
    assert!(passes >= 2, "{missed}");
    let chains = [hit(1, 0, "ok", 1), (2, Ended::Missed { passes })];
    assert_eq!(c[FIELD], listed(&chains)[FIELD]);
    let written = summary(dir.path());
    assert_eq!(written[FIELD], c[FIELD], "{written}");
    assert_eq!(outcomes(&written[FIELD]), 2);
    assert_eq!(
        written["steps"][1][FIELD],
        json!({"layer":null,"selector":null,"pass":passes,"outcome":"missed"})
    );
    let err = stderr(&out);
    assert!(
        err.contains(&format!("chainHit: no layer after {passes} passes")),
        "{err}"
    );
    for (_, ended) in &chains {
        the_line_once(&err, ended);
    }
}

#[test]
fn a_chain_a_layer_s_failure_ended_is_listed_as_failed() {
    let host = Host::new("chain-hit-d");
    let dir = tempfile::tempdir().expect("a debug dir");
    let refused = Answer::new("500 Internal Server Error", r#"{"error":"boom"}"#);
    let (port, _) = ios_runner(vec![screen(&["ok", "b"])], vec![refused]);
    let debug = dir.path().display().to_string();
    let out = run(&host, FLOW_3, port, &["--debug-output", &debug]);
    assert_ne!(out.status.code(), Some(0), "{}", stderr(&out));
    let d = said(&out);
    let ended = Ended::Failed {
        layer: 0,
        selector: "{ id=\"ok\" }".into(),
        pass: 1,
    };
    assert_eq!(
        d[FIELD],
        json!([{"step":1,"layer":0,"selector":"{ id=\"ok\" }","pass":1,"outcome":"failed"}]),
        "{d}"
    );
    assert_eq!(d[FIELD], listed(&[(1, ended.clone())])[FIELD]);
    assert_eq!(outcomes(&d[FIELD]), 1);
    let written = summary(dir.path());
    assert_eq!(written[FIELD], d[FIELD], "{written}");
    assert_eq!(outcomes(&written[FIELD]), 1);
    assert_eq!(written["steps"][0][FIELD], ended.fields()[FIELD]);
    the_line_once(&stderr(&out), &ended);
    assert!(
        d.get("failure").is_some() || d.get("error").is_some(),
        "the runner's failure is still said: {d}"
    );
}

#[test]
fn a_run_with_no_chain_lists_none() {
    let host = Host::new("chain-hit-none");
    let (port, _) = ios_runner(vec![screen(&["ok"])], vec![landed("ok")]);
    let out = run(&host, NO_CHAIN, port, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(said(&out)[FIELD], json!([]));
    assert!(!stderr(&out).contains(FIELD), "{}", stderr(&out));
}
