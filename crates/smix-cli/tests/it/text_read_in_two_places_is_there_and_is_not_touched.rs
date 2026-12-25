//! Words recognition reads in two places are on the screen, and an act that
//! needs one place refuses them, naming both. They used to be answered "not
//! on screen" on iOS, and Android touched the first.

use super::a_chain_hit_is_said_the_same_everywhere::{run, screen, stderr};
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{OCR, TOUCH, count, failed_tap};
use super::an_act_is_read_back::{json as answer, ok};
use super::plain_runner::{Asked, runner};
use serde_json::json;

fn read_twice() -> (u16, Asked) {
    let twice = json!({ "ok": true, "found": true, "frame": null,
        "places": [[0.4, 0.7, 0.2, 0.05], [0.1, 0.05, 0.2, 0.05]] });
    let health = json!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = json!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", answer(health)),
        ("/session/open", answer(session)),
        ("/tree", screen(&["ok"])),
        ("/find-text-by-ocr", answer(twice)),
    ];
    runner(&paths, ok())
}

const PLACES: &str =
    "OCR read \"Continue\" in 2 places on screen, centred at (0.200, 0.075), (0.500, 0.725)";

#[test]
fn find_and_a_flow_s_assertion_say_it_is_there() {
    let m = machine("ocr-twice-find");
    let (port, asked) = read_twice();
    let at = port.to_string();
    let find = [
        "find",
        "ocrText:Continue",
        "--platform",
        "ios",
        "--runner-port",
        &at,
        "--json",
    ];
    let out = smix(&m, &find)
        .env_remove("SMIX_DEVICE")
        .output()
        .expect("smix runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let found: serde_json::Value = serde_json::from_slice(&out.stdout).expect("one object");
    assert_eq!(found["exists"], true, "{found}");
    assert_eq!(count(&asked.methods(), OCR), 1);
    std::fs::remove_dir_all(&m).unwrap();

    let host = Host::new("ocr-twice-flow");
    let (port, _) = read_twice();
    let flow = "appId: jp.example.app\n---\n- assertVisible: { ocrText: Continue }\n\
                - extendedWaitUntil: { visible: { ocrText: Continue }, timeout: 1000 }\n";
    let out = run(&host, flow, port, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn a_tap_touches_neither_and_names_both() {
    let (port, asked) = read_twice();
    let (said, code) = failed_tap(
        "ocr-twice-tap",
        "ocrText:Continue",
        &["--timeout-ms", "300"],
        port,
    );
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(said["code"], "AMBIGUOUS", "{said}");
    assert_eq!(said["cause"], "flow", "{said}");
    assert!(
        said["message"].as_str().is_some_and(|m| m.contains(PLACES)),
        "{said}"
    );
    assert_eq!(count(&asked.methods(), TOUCH), 0, "{:?}", asked.methods());
}

#[test]
fn a_flow_s_tap_touches_neither_and_names_both() {
    let host = Host::new("ocr-twice-flow-tap");
    let (port, asked) = read_twice();
    let flow = "appId: jp.example.app\n---\n- tapOn: { ocrText: Continue }\n";
    let out = run(&host, flow, port, &[]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr(&out));
    assert!(stderr(&out).contains(PLACES), "{}", stderr(&out));
    assert_eq!(count(&asked.methods(), TOUCH), 0, "{:?}", asked.methods());
}
