//! A tap, a double tap or a long press that sent no touch says why, on
//! either platform: the element is not there, off the screen, under
//! something, or still moving. A screen without the app and a touch that
//! went in say nothing of the kind.

use std::time::Duration;

use serde_json::{Value, json};
use smix_driver::settle::Settle;
use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, Platform, SimctlDriver};
use smix_error::FailureCode;
use smix_selector_resolver::failure::{ExpectationFailure, WhyUntouched};

use crate::a_button_under_a_later_sibling_is_not_touched::{TOUCHES, node, touches};
use crate::plain_runner::{Answer, Asked, runner_that};
use crate::text_tap_fixture::{BOTH, id};

const SCREEN: [i32; 4] = [0, 0, 1000, 2000];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shows {
    Nothing,
    ButtonBelowTheScreen,
    ButtonWithoutSize,
    ButtonUnderASheet,
    MovingButton,
    NoApp,
    Button,
}

/// `/tree` at the look numbered `look`.
fn tree(platform: Platform, shows: Shows, look: usize) -> String {
    let still = [400, 1000, 200, 100];
    let mut button = node("button", "go", still, &[]);
    let mut sheet = node("other", "pay-sheet", [0, 800, 1000, 1200], &[]);
    let children = match shows {
        Shows::Nothing | Shows::NoApp => vec![],
        Shows::Button => vec![button],
        Shows::ButtonBelowTheScreen => vec![node("button", "go", [400, 2400, 200, 100], &[])],
        Shows::ButtonWithoutSize => vec![node("button", "go", [400, 1000, 0, 0], &[])],
        Shows::MovingButton => {
            let y = 200 + 60 * i32::try_from(look % 20).expect("small");
            vec![node("button", "go", [400, y, 200, 100], &[])]
        }
        Shows::ButtonUnderASheet => {
            match platform {
                Platform::Ios => button["hittable"] = json!(false),
                Platform::Android => {
                    button["drawingOrder"] = json!(1);
                    sheet["drawingOrder"] = json!(2);
                    sheet["takesTouches"] = json!(true);
                }
            }
            vec![button, sheet]
        }
    };
    match platform {
        Platform::Ios => {
            let window = node("window", "", SCREEN, &children);
            node("application", "", SCREEN, &[window]).to_string()
        }
        Platform::Android => {
            let mut window = node("android.widget.FrameLayout", "content", SCREEN, &children);
            let kind = if shows == Shows::NoApp {
                "system"
            } else {
                "application"
            };
            window["window"] =
                json!({"package": "jp.example.app", "kind": kind, "focused": true, "layer": 1});
            node("android.view.WindowRoot", "", SCREEN, &[window]).to_string()
        }
    }
}

/// A driver on a runner that shows `shows` and delivers a touch to the
/// element `lands_in`.
fn driver(platform: Platform, shows: Shows, lands_in: &'static str) -> (Box<dyn Driver>, Asked) {
    let (port, asked) = runner_that(move |path, _, earlier| match path {
        "/tree" => Answer::new("200 OK", tree(platform, shows, earlier)),
        "/display" => Answer::new(
            "200 OK",
            r#"{"width":1000,"height":2000,"pixelsPerPoint":2.0}"#,
        ),
        p if TOUCHES.contains(&p) => {
            let frame = json!({"x": 400, "y": 1000, "w": 200, "h": 100});
            let touched = json!({
                "ok": true, "complete": true, "reader": "accessibility", "x": 500, "y": 1050,
                "chain": [{"identifier": lands_in, "label": "", "frame": frame}],
            });
            Answer::new("200 OK", touched.to_string())
        }
        _ => Answer::new("404 Not Found", r#"{"ok":false}"#),
    });
    let runner = HttpRunnerClient::new(port);
    let mut driver: Box<dyn Driver> = match platform {
        Platform::Ios => Box::new(SimctlDriver::new(runner)),
        Platform::Android => Box::new(AndroidDriver::new(runner)),
    };
    driver.set_settle(Settle::new(Duration::from_millis(300), 2));
    (driver, asked)
}

const ACTS: [&str; 3] = ["tap", "double tap", "long press"];

async fn act(driver: &dyn Driver, act: &str) -> Result<(), ExpectationFailure> {
    let (go, once) = (id("go"), Duration::ZERO);
    match act {
        "tap" => driver.tap_for(&go, None, once).await.map(drop),
        "double tap" => driver.double_tap(&go, None, once).await,
        _ => {
            let hold = Duration::from_millis(500);
            driver.long_press_for(&go, hold, None, once).await.map(drop)
        }
    }
}

#[tokio::test]
async fn every_refusal_before_a_touch_says_what_kept_it_off() {
    let mut checked = 0;
    for platform in BOTH {
        for (shows, why) in [
            (Shows::Nothing, WhyUntouched::NotThere),
            (Shows::ButtonBelowTheScreen, WhyUntouched::OffScreen),
            (Shows::ButtonWithoutSize, WhyUntouched::OffScreen),
            (Shows::ButtonUnderASheet, WhyUntouched::Covered),
            (Shows::MovingButton, WhyUntouched::StillMoving),
        ] {
            for verb in ACTS {
                let (driver, asked) = driver(platform, shows, "go");
                let e = act(driver.as_ref(), verb).await.expect_err(verb);
                let said = e.untouched.as_ref();
                assert_eq!(
                    said.map(|u| u.why),
                    Some(why),
                    "{platform:?} {shows:?} {verb}: {}",
                    e.message
                );
                let by = said.and_then(|u| u.by.as_deref()).unwrap_or_default();
                assert_eq!(
                    by.contains("pay-sheet"),
                    why == WhyUntouched::Covered,
                    "{platform:?} {shows:?} {verb}: {by}"
                );
                assert_eq!(touches(&asked), 0, "{:?}", asked.methods());
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 30);
}

#[tokio::test]
async fn a_screen_without_the_app_says_nothing_of_the_element() {
    for verb in ACTS {
        let (driver, asked) = driver(Platform::Android, Shows::NoApp, "go");
        let e = act(driver.as_ref(), verb).await.expect_err(verb);
        assert_eq!(e.code, FailureCode::ScreenNotRead, "{verb}: {}", e.message);
        assert_eq!((e.untouched, e.unread_looks), (None, Some(1)), "{verb}");
        assert_eq!(touches(&asked), 0, "{:?}", asked.methods());
    }
}

#[tokio::test]
async fn a_touch_that_went_in_beside_its_target_is_not_said_unsent() {
    let mut checked = 0;
    for platform in BOTH {
        for verb in ACTS {
            let (driver, asked) = driver(platform, Shows::Button, "another");
            let e = act(driver.as_ref(), verb).await.expect_err(verb);
            assert_eq!(e.code, FailureCode::TapMissed, "{platform:?} {verb}");
            assert_eq!(e.untouched, None, "{platform:?} {verb}");
            assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
}

/// What a tap by id is told by the runner it is sent to.
#[tokio::test]
async fn a_tap_by_id_says_what_its_runner_saw() {
    let answers: [(Value, Option<WhyUntouched>); 4] = [
        (
            json!({"ok": false, "seen": "not-hittable"}),
            Some(WhyUntouched::OutOfReach),
        ),
        (
            json!({"ok": false, "seen": "not-hittable", "stillMoving": true}),
            Some(WhyUntouched::StillMoving),
        ),
        (
            json!({"ok": false, "seen": "not-hittable", "timeRanOut": true}),
            Some(WhyUntouched::OutOfReach),
        ),
        (json!({"ok": false, "timeRanOut": true}), None),
    ];
    for platform in BOTH {
        for (answer, why) in answers.clone() {
            let said = answer.to_string();
            let (port, _asked) = runner_that(move |path, _, _| match path {
                "/tap-by-id" => Answer::new("200 OK", said.clone()),
                _ => Answer::new("404 Not Found", ""),
            });
            let runner = HttpRunnerClient::new(port);
            let driver: Box<dyn Driver> = match platform {
                Platform::Ios => Box::new(SimctlDriver::new(runner)),
                Platform::Android => Box::new(AndroidDriver::new(runner)),
            };
            let e = driver
                .tap_by_id("go", Duration::ZERO)
                .await
                .expect_err("not tapped");
            assert_eq!(e.untouched.map(|u| u.why), why, "{platform:?} {answer}");
        }
    }
}

/// A runner that could not look or could not press is a runner's failure,
/// and one that failed after it pressed is not told as a touch unsent.
#[tokio::test]
async fn a_tap_by_id_its_runner_failed_is_not_an_absent_element() {
    let mut checked = 0;
    for platform in BOTH {
        for failed in ["look", "place", "press", "a step named later"] {
            let said = json!({"ok": false, "failed": failed}).to_string();
            let (port, _asked) = runner_that(move |path, _, _| match path {
                "/tap-by-id" => Answer::new("200 OK", said.clone()),
                _ => Answer::new("404 Not Found", ""),
            });
            let runner = HttpRunnerClient::new(port);
            let driver: Box<dyn Driver> = match platform {
                Platform::Ios => Box::new(SimctlDriver::new(runner)),
                Platform::Android => Box::new(AndroidDriver::new(runner)),
            };
            let e = driver
                .tap_by_id("go", Duration::ZERO)
                .await
                .expect_err("not tapped");
            assert_eq!(e.code, FailureCode::DriverError, "{platform:?} {failed}");
            assert_eq!(e.untouched, None, "{platform:?} {failed}");
            checked += 1;
        }
    }
    assert_eq!(checked, 8);
}
