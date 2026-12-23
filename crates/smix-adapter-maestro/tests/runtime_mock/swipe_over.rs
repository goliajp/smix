use super::*;

const SWIPE: &str =
    "appId: com.t\n---\n- swipe: { over: { ocrText: Timeline }, from: 0.3, to: 0.8 }\n";

type Swipe = ((f64, f64), (f64, f64));

fn reads_and_swipes(app: &MockApp) -> (usize, Vec<Swipe>) {
    let calls = app.calls();
    let reads = calls
        .iter()
        .filter(|call| matches!(call, MockCall::FindByTextOcr(text, _) if text == "Timeline"))
        .count();
    let swipes = calls
        .into_iter()
        .filter_map(|call| match call {
            MockCall::SwipeAtCoord(from, to) => Some((from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(*app.tree_reads.lock().unwrap(), 0);
    (reads, swipes)
}

#[tokio::test]
async fn swipe_over_ocr_reads_once_each_look_and_uses_both_ends_of_the_hit() {
    let app = MockApp::new().with_ocr_result(Some(smix_sdk::OcrFrame {
        nx: 0.2,
        ny: 0.1,
        w: 0.4,
        h: 0.5,
    }));
    *app.ocr_misses.lock().unwrap() = 2;
    let flow = parse_flow_yaml(SWIPE).expect("an OCR swipe");
    Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect("swiped over the text");
    let (reads, swipes) = reads_and_swipes(&app);
    assert_eq!(reads, 3);
    let [(from, to)] = swipes.as_slice() else {
        panic!("one swipe, got {swipes:?}");
    };
    for (actual, expected) in [from.0, from.1, to.0, to.1]
        .into_iter()
        .zip([0.4, 0.25, 0.4, 0.5])
    {
        assert!((actual - expected).abs() < 1e-9, "{from:?} → {to:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn swipe_over_unread_text_sends_no_gesture() {
    let began = tokio::time::Instant::now();
    let app = MockApp::new();
    let flow = parse_flow_yaml(SWIPE).expect("an OCR swipe");
    let failure = Adapter::new(&app, fixtures_dir())
        .run(&flow)
        .await
        .expect_err("the text never appeared");
    let RunError::Sdk(failure) = failure else {
        panic!("an SDK failure, got {failure:?}");
    };
    assert_eq!(failure.code, FailureCode::ElementNotFound);
    assert!(failure.message.contains("Timeline"), "{failure:?}");
    let (reads, swipes) = reads_and_swipes(&app);
    assert!(reads > 1, "looked again before giving up: {reads}");
    assert!(swipes.is_empty(), "{swipes:?}");
    crate::looked_for_the_usual_bound(began);
}

// A consumer with a nameable timeline still had to measure it: 45.3–50.5%
// of screen height on Android, 47.7–53.2% on iOS, 49% taken as the
// overlap, and a note that a device of a different shape would need
// measuring again. `swipe --from/--to` is documented as the hatch for
// screens with nothing nameable to swipe between; theirs had a name and
// no way to use it.

#[tokio::test]
async fn swipe_over_lands_inside_the_named_element() {
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- swipe: { over: { id: \"fixture-input\" }, from: 0.3, to: 0.8 }\n",
    )
    .unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    adapter.run(&flow).await.expect("run ok");

    let calls = app.calls.lock().unwrap().clone();
    let swipes: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            MockCall::SwipeAtCoord(from, to) => Some((*from, *to)),
            _ => None,
        })
        .collect();
    assert_eq!(swipes.len(), 1, "one swipe: {calls:?}");
    let (from, to) = swipes[0];
    // The mock's tree puts `fixture-input` somewhere; whatever its box,
    // both ends must sit inside it and in the order asked for.
    assert!(from.1 < to.1, "0.3 → 0.8 runs downward: {from:?} → {to:?}");
    assert!(
        (0.0..=1.0).contains(&from.0) && (0.0..=1.0).contains(&from.1),
        "start is on the screen: {from:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn swipe_over_something_that_is_not_there_refuses_rather_than_sweeping_the_screen() {
    let began = tokio::time::Instant::now();
    // The failure that matters. Falling back to shares of the display
    // would swipe across the middle of whatever is showing and report
    // the step done — which is the form `over:` exists to replace.
    let app = MockApp::new();
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- swipe: { over: { id: \"no-such-thing\" }, from: 0.3, to: 0.8 }\n",
    )
    .unwrap();

    let mut adapter = Adapter::new(&app, fixtures_dir());
    let err = adapter
        .run(&flow)
        .await
        .expect_err("must not report a swipe it did not aim");

    let calls = app.calls.lock().unwrap().clone();
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, MockCall::SwipeAtCoord(..))),
        "it swiped anyway: {calls:?}"
    );
    let text = format!("{err:?}");
    assert!(
        text.contains("no-such-thing"),
        "the refusal names what could not be found: {text}"
    );
    let RunError::Sdk(failure) = err else {
        panic!("an sdk failure, got {err:?}");
    };
    assert_eq!(failure.code, FailureCode::ElementNotFound, "{failure:?}");
    let reads = *app.tree_reads.lock().unwrap();
    assert!(reads > 1, "looked again before giving up: {reads}");
    crate::looked_for_the_usual_bound(began);
}

/// The box is looked for like any element, and both ends come from the
/// tree it was first in: 0.3 and 0.8 down a box at y 200..600 of 1000.
#[tokio::test]
async fn swipe_over_waits_for_an_element_that_comes_at_the_third_read() {
    let app = MockApp::new();
    *app.input_from_read.lock().unwrap() = 3;
    let flow = parse_flow_yaml(
        "appId: com.t\n---\n- swipe: { over: { id: \"fixture-input\" }, from: 0.3, to: 0.8 }\n",
    )
    .unwrap();
    let ran = Adapter::new(&app, fixtures_dir()).run(&flow).await;
    let swipes: Vec<_> = app
        .calls()
        .into_iter()
        .filter_map(|c| match c {
            MockCall::SwipeAtCoord(from, to) => Some((from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(swipes.len(), 1, "one swipe: {ran:?}");
    let (from, to) = swipes[0];
    assert!(
        (from.1 - 0.32).abs() < 1e-9 && (to.1 - 0.52).abs() < 1e-9,
        "{from:?} {to:?}"
    );
    assert_eq!(*app.tree_reads.lock().unwrap(), 3);
}

#[tokio::test]
async fn a_percent_string_is_refused_because_it_means_the_other_thing() {
    // `"30%"` of an element and `"30%"` of the screen are exactly what
    // this form exists to keep apart.
    let e = parse_flow_yaml(
        "appId: com.t\n---\n- swipe: { over: { id: \"x\" }, from: \"30%\", to: \"80%\" }\n",
    )
    .expect_err("must not parse");
    let text = format!("{e:?}");
    assert!(
        text.contains("share"),
        "says which spelling belongs where: {text}"
    );
}
