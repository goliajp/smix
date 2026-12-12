//! Text only recognition can read is looked for for the usual wait by a
//! flow's `tapOn: { ocrText }` and by `smix long-press ocrText:`, neither of
//! which says how long.

use super::a_chain_hit_is_said_the_same_everywhere::{run, screen, stderr};
use super::a_device_change_is_read_back::Host;
use super::a_scope_is_taken_in_turn::machine;
use super::a_tap_looks_for_its_target_as_long_as_it_is_told::{OCR, TOUCH, count};
use super::an_act_is_read_back::{json as answer, ok, result_of};
use super::plain_runner::{Asked, runner};
use serde_json::json;

/// An iOS runner whose text recognition finds nothing twice, then the text.
fn text_at_third_read() -> (u16, Asked) {
    let none = answer(json!({ "ok": true, "found": false }));
    let found = json!({ "ok": true, "found": true, "frame": [0.4, 0.45, 0.2, 0.05] });
    let health = json!({ "ok": true, "runnerVersion": env!("CARGO_PKG_VERSION") });
    let session = json!({ "sessionId": "S1", "activatedOnce": true });
    let paths = [
        ("/health", answer(health)),
        ("/session/open", answer(session)),
        ("/tree", screen(&["ok"])),
        ("/find-text-by-ocr", none.clone()),
        ("/find-text-by-ocr", none),
        ("/find-text-by-ocr", answer(found)),
    ];
    runner(&paths, ok())
}

/// The text was read three times and one touch sent; a long press is the
/// same request, held.
fn read_three_times_and_touched_once(asked: &Asked) {
    let asked = asked.methods();
    assert_eq!(count(&asked, OCR), 3, "{asked:?}");
    assert_eq!(count(&asked, TOUCH), 1, "{asked:?}");
}

#[test]
fn a_flow_s_tap_on_text_that_comes_at_the_third_read_is_made() {
    let host = Host::new("ocr-flow");
    let (port, asked) = text_at_third_read();
    let flow = "appId: jp.example.app\n---\n- tapOn: { ocrText: Continue }\n";
    let out = run(&host, flow, port, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    read_three_times_and_touched_once(&asked);
}

#[test]
fn a_long_press_on_text_that_comes_at_the_third_read_is_made() {
    let m = machine("ocr-long-press");
    let (port, asked) = text_at_third_read();
    let press = ["long-press", "ocrText:Continue", "--platform", "ios"];
    result_of(&m, &press, port);
    read_three_times_and_touched_once(&asked);
    std::fs::remove_dir_all(&m).unwrap();
}
