//! The platform table and the drivers agree: every verb with a row is
//! asked of a device of every system, and is refused where the table
//! refuses it, in the cell's words, and nowhere else.

use crate::a_fill_returns_what_the_field_read::email;
use crate::runner_answers::{answers, device};
use smix_driver::{Driver, TypedAsk};
use smix_input::{Drag, Mouse, SwipeDirection, WindowSize};
use smix_sdk::ExpectationFailure;
use smix_sdk::device_control::{Availability, DeviceOs, VERB_PLATFORMS, VerbCell};
use std::time::Duration;

const FROM: (f64, f64) = (0.5, 0.8);
const TO: (f64, f64) = (0.5, 0.2);

/// Ask `driver` for the verb a row is named after.
async fn ask(driver: &dyn Driver, verb: &str) -> Result<(), ExpectationFailure> {
    let hover = Mouse::Hover { at: (0.5, 0.5) };
    let size = WindowSize {
        width_dp: 800,
        height_dp: 600,
    };
    match verb {
        "rotate_crown" => driver.rotate_crown(1.0, None).await,
        "mouse" => driver.mouse(&hover).await,
        "set_window_size" => driver.set_window_size(None, size).await.map(drop),
        "window_bounds" => driver.window_bounds(None).await.map(drop),
        "set_text" => driver
            .set_text(
                &email(),
                "text",
                &TypedAsk::default(),
                None,
                false,
                Duration::from_secs(1),
            )
            .await
            .map(drop),
        "press_key_combo" => {
            let combo = "cmd+a".parse().expect("a combination");
            driver.press_key_combo(&combo).await
        }
        "drag" => driver.drag(&Drag::new(FROM, TO)).await,
        "double_tap_at_norm_coord" => {
            let done = driver.double_tap_at_norm_coord(0.5, 0.5).await;
            done.map(drop)
        }
        "long_press_at_norm_coord" => {
            let done = driver.long_press_at_norm_coord(0.5, 0.5, 600).await;
            done.map(drop)
        }
        "swipe_once" => driver.swipe_once(SwipeDirection::Up).await,
        "swipe_at_norm_coord" => driver.swipe_at_norm_coord(FROM, TO).await,
        "find_text_by_ocr" => {
            let locales = ["en".to_string()];
            let read = driver.find_text_by_ocr("text", &locales, "accurate").await;
            read.map(drop)
        }
        other => panic!("{other} has a row and nothing here asks for it"),
    }
}

/// The last request a verb sends where it works.
fn route(verb: &str, os: DeviceOs) -> &'static str {
    let android = os == DeviceOs::Android;
    match verb {
        "rotate_crown" => "/rotate-crown",
        "mouse" => "/mouse-at-norm-coord",
        "set_window_size" => "/window-size",
        "window_bounds" => "/window-bounds",
        "set_text" => "/input-text",
        "press_key_combo" if android => "/press-key-combo",
        // the host presses the key; the runner only says where it can go
        "press_key_combo" => "/keyboard-state",
        "drag" => "/drag-at-norm-coord",
        "double_tap_at_norm_coord" if android => "/double-tap-at-norm-coord",
        "long_press_at_norm_coord" if android => "/long-press-at-norm-coord",
        "double_tap_at_norm_coord" | "long_press_at_norm_coord" => "/tap-at-norm-coord",
        "swipe_once" => "/swipe-once",
        "swipe_at_norm_coord" => "/swipe-at-norm-coord",
        "find_text_by_ocr" => "/find-text-by-ocr",
        other => panic!("{other} has a row and no route here"),
    }
}

/// The verbs a driver refuses knowing its runner has no route for them.
const REFUSED_UNASKED: [&str; 4] = ["mouse", "set_window_size", "window_bounds", "set_text"];

/// What the runner itself said when it refused for its system.
fn saw(os: DeviceOs, route: &str) -> Option<String> {
    let said = answers(os)?.get(route)?["saw"].as_str()?.to_string();
    Some(said)
}

#[tokio::test]
async fn a_verb_is_refused_exactly_where_the_table_refuses_it() {
    let (mut worked, mut refused, mut not_measured, mut unasked) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for (verb, row) in VERB_PLATFORMS {
        for (os, cell) in DeviceOs::ALL.into_iter().zip(row) {
            let on = format!("{verb} on {}", os.name());
            let cell = match cell {
                VerbCell::Measured(cell) => cell,
                VerbCell::NotMeasured => {
                    not_measured += 1;
                    continue;
                }
            };
            let (driver, asked, _) =
                device(os).expect("a measured system has its runner's answers");
            let answer = ask(driver.as_ref(), verb).await;
            let sent: Vec<String> = asked
                .lock()
                .expect("log")
                .iter()
                .map(|r| r.0.clone())
                .collect();
            match (cell, answer) {
                (Availability::Works, Ok(())) => {
                    worked += 1;
                    if sent.last().map(String::as_str) != Some(route(verb, os)) {
                        wrong.push(format!("{on} said it was done and sent {sent:?}"));
                    }
                }
                (Availability::RefusedByName { why, instead, .. }, Err(failure)) => {
                    refused += 1;
                    if REFUSED_UNASKED.contains(verb) {
                        unasked += 1;
                        if !sent.is_empty() {
                            wrong.push(format!("{on} is refused after sending {sent:?}"));
                        }
                    }
                    let said = failure.to_prompt();
                    if !said.contains(why) {
                        wrong.push(format!("{on} is not refused in the cell's words: {said}"));
                    }
                    // a combination's own failure names the keyboard to connect
                    if *verb != "press_key_combo" && !said.contains(instead) {
                        wrong.push(format!("{on} does not say what to do instead: {said}"));
                    }
                }
                (Availability::Works, Err(failure)) => {
                    wrong.push(format!(
                        "{on} works in the table and was refused: {failure}"
                    ));
                }
                (Availability::RefusedByName { .. }, Ok(())) => {
                    wrong.push(format!("{on} is refused in the table and was done"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!((worked, refused, not_measured), (28, 20, 12));
    assert_eq!(unasked, 12);
}

/// A refusal a runner makes for its system is told in the table's sentence;
/// what the runner said is kept in the hint.
#[tokio::test]
async fn a_runner_s_own_refusal_is_told_in_the_table_s_words() {
    let mut checked = 0;
    for (verb, os, route) in [
        ("rotate_crown", DeviceOs::Ios, "/rotate-crown"),
        ("rotate_crown", DeviceOs::Tvos, "/rotate-crown"),
        ("drag", DeviceOs::Tvos, "/drag-at-norm-coord"),
        ("find_text_by_ocr", DeviceOs::Watchos, "/find-text-by-ocr"),
    ] {
        let saw = saw(os, route).expect("the runner refuses it");
        let (driver, asked, _) = device(os).expect("known");
        let failure = ask(driver.as_ref(), verb).await.expect_err("refused");
        assert_eq!(asked.methods(), [format!("POST {route}")]);
        assert!(!failure.message.contains(&saw), "{}", failure.message);
        let hint = failure.hint.as_deref().expect("a hint");
        assert!(hint.contains(&saw), "{hint}");
        assert_eq!(failure.cause, smix_error::Cause::Flow);
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// The combination an iPhone simulator takes goes to its host, not to the
/// runner.
#[tokio::test]
async fn a_combination_is_pressed_by_the_host_of_an_iphone_simulator() {
    let (driver, asked, keys) = device(DeviceOs::Ios).expect("known");
    ask(driver.as_ref(), "press_key_combo")
        .await
        .expect("pressed");
    assert_eq!(*keys.0.lock().expect("keys"), ["meta+a"]);
    assert_eq!(asked.methods(), ["GET /keyboard-state"]);
}
