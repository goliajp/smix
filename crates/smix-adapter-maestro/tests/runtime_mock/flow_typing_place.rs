//! A flow that types into a place sends that place as the target: a point
//! as the flow gave it, words read off the screen where they are read once
//! the tap has given the focus.

use super::*;
use smix_adapter_maestro::Step;

fn frame(nx: f64, ny: f64) -> smix_sdk::OcrFrame {
    smix_sdk::OcrFrame {
        nx,
        ny,
        w: 0.25,
        h: 0.125,
    }
}

async fn run(app: &MockApp, step: &str) {
    let flow = parse_flow_yaml(&format!("appId: com.t\n---\n- {step}\n")).unwrap();
    run_flow(app, &flow).await;
}

async fn run_flow(app: &MockApp, flow: &smix_adapter_maestro::Flow) {
    Adapter::new(app, fixtures_dir())
        .run(flow)
        .await
        .expect("run ok");
}

/// A flow built in code that types `abc` at (0.25, 0.5): YAML keeps a point
/// out of `inputText`, a `Flow` value does not.
fn typing_at_a_point(set: bool) -> smix_adapter_maestro::Flow {
    let method = if set { ", method: setText" } else { "" };
    let mut flow = parse_flow_yaml(&format!(
        "appId: com.t\n---\n- inputText: {{ id: f, text: abc{method} }}\n"
    ))
    .unwrap();
    let point = Selector::Point { nx: 0.25, ny: 0.5 };
    match &mut flow.steps[..] {
        [Step::InputTextInto(args)] => args.selector = point,
        [Step::SetText(args)] => args.selector = Some(point),
        other => panic!("{other:?}"),
    }
    flow
}

/// Every tap at a place, the flow's and the fill's own, in order.
fn taps(app: &MockApp) -> Vec<MockCall> {
    app.calls()
        .into_iter()
        .filter(|c| matches!(c, MockCall::TapAtCoord(..)))
        .collect()
}

fn typed_at(app: &MockApp) -> Vec<MockCall> {
    app.calls()
        .into_iter()
        .filter(|c| {
            matches!(
                c,
                MockCall::Fill(..)
                    | MockCall::SetText(..)
                    | MockCall::FillAt(..)
                    | MockCall::SetTextAt(..)
            )
        })
        .collect()
}

#[tokio::test]
async fn a_point_the_flow_gave_is_the_place_sent_and_the_fill_taps_it() {
    let mut walked = 0;
    for (set, want) in [
        (false, MockCall::FillAt((0.25, 0.5), "abc".into())),
        (true, MockCall::SetTextAt((0.25, 0.5), "abc".into())),
    ] {
        let app = MockApp::new();
        run_flow(&app, &typing_at_a_point(set)).await;
        assert_eq!(typed_at(&app), [want], "{set}");
        // the place fill taps the point itself: the flow touches nothing first
        assert_eq!(taps(&app), [MockCall::TapAtCoord(0.25, 0.5)], "{set}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn words_that_moved_after_the_tap_are_sent_where_they_are_read_then() {
    let mut walked = 0;
    for (after, sent) in [
        (Some(frame(0.5, 0.75)), (0.625, 0.8125)),
        // not read again: the place of the tap stays
        (None, (0.125, 0.0625)),
    ] {
        let app = MockApp::new().with_ocr_result(Some(frame(0.0, 0.0)));
        *app.ocr_after_tap.lock().unwrap() = Some(after);
        run(&app, "inputText: { ocrText: \"Email\", text: abc }").await;
        assert_eq!(
            typed_at(&app),
            [MockCall::FillAt(sent, "abc".into())],
            "{after:?}"
        );
        // one tap gives the focus; a second would move the caret
        assert_eq!(taps(&app), [MockCall::TapAtCoord(0.125, 0.0625)]);
        let calls = app.calls();
        let tap = calls
            .iter()
            .position(|c| matches!(c, MockCall::TapAtCoord(..)))
            .expect("the words are tapped");
        let looks_after = calls[tap..]
            .iter()
            .filter(|c| matches!(c, MockCall::FindByTextOcr(..)))
            .count();
        assert_eq!(looks_after, 1, "located once more: {calls:?}");
        walked += 1;
    }
    // an anchored field the tap moved 300 lower is sent where it is then
    let app = moving_by(300.0);
    run(&app, ANCHORED).await;
    assert_eq!(taps(&app), [MockCall::TapAtCoord(0.6, 0.45)]);
    assert_eq!(
        typed_at(&app),
        [MockCall::FillAt((0.6, 0.75), "abc".into())]
    );
    walked += 1;
    assert_eq!(walked, 3);
}

/// `fixture-input`, whose centre is (0.5, 0.4) of the mock's screen, moved
/// down by `px` of its 1000 once a place on it is tapped.
fn moving_by(px: f64) -> MockApp {
    let app = MockApp::new();
    *app.move_by.lock().unwrap() = px;
    *app.input_moves_when_tapped.lock().unwrap() = true;
    app
}

const ANCHORED: &str =
    "inputText: { anchored: { anchor: { id: fixture-input }, dx: 0.1, dy: 0.05 }, text: abc }";

#[tokio::test]
async fn a_second_look_that_fails_sends_the_place_of_the_tap() {
    // the field still on the screen, 350 lower: its point 0.3 below is not
    let app = moving_by(350.0);
    let step = ANCHORED.replace("dy: 0.05", "dy: 0.3");
    run(&app, &step).await;
    assert_eq!(taps(&app), [MockCall::TapAtCoord(0.6, 0.7)]);
    assert_eq!(typed_at(&app), [MockCall::FillAt((0.6, 0.7), "abc".into())]);
}

/// On iOS the keyboard a tap brings up can move the form after the tap has
/// answered: the words are read again once that has had its time.
#[tokio::test(start_paused = true)]
async fn on_ios_the_second_look_waits_for_what_the_tap_moves() {
    use std::time::Duration;
    let mut walked = 0;
    for (platform, moves_for, sent) in [
        (smix_driver::Platform::Ios, 300, (0.625, 0.8125)),
        // android is read again at once
        (smix_driver::Platform::Android, 300, (0.125, 0.0625)),
        (smix_driver::Platform::Android, 0, (0.625, 0.8125)),
    ] {
        let app = MockApp::new()
            .with_platform(platform)
            .with_ocr_result(Some(frame(0.0, 0.0)));
        *app.ocr_after_tap.lock().unwrap() = Some(Some(frame(0.5, 0.75)));
        *app.ocr_moves_for.lock().unwrap() = Duration::from_millis(moves_for);
        run(&app, "inputText: { ocrText: \"Email\", text: abc }").await;
        let want = MockCall::FillAt(sent, "abc".into());
        assert_eq!(typed_at(&app), [want], "{platform:?} {moves_for}");
        walked += 1;
    }
    assert_eq!(walked, 3);
}
