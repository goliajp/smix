//! A swipe direction is the way the finger travels; a scroll direction is
//! which way to look for content. Both are read off what reaches the runner.

use smix_sdk::device_control::{Availability, DeviceOs, verb_availability};
use smix_sdk::{App, HttpRunnerClient, SimctlClient, SimctlDriver, SwipeDirection};

use crate::plain_runner::{Answer, Asked};

fn yes() -> Answer {
    Answer::new("200 OK", r#"{"ok":true}"#)
}

/// What a runner's server answers for a path it does not serve.
fn no_such_route() -> Answer {
    Answer::new("404 Not Found", "")
}

/// A runner that gives each listed path its answer and any other path
/// `otherwise`, and an app driving it.
fn app_on(paths: &[(&str, Answer)], otherwise: Answer) -> (Asked, App) {
    let (port, asked) = crate::plain_runner::runner(paths, otherwise);
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

async fn runner() -> (Asked, App) {
    app_on(&[], yes())
}

/// Every request the runner got, as (route, body).
async fn asked(server: &Asked) -> Vec<(String, serde_json::Value)> {
    server.lock().expect("log").clone()
}

fn a_coordinate_swipe(path: ((f64, f64), (f64, f64))) -> (String, serde_json::Value) {
    let (from, to) = path;
    (
        "/swipe-at-norm-coord".to_string(),
        serde_json::json!({"fromNx": from.0, "fromNy": from.1, "toNx": to.0, "toNy": to.1}),
    )
}

/// One step of a screen scroll: where it looks and the finger's path.
fn a_screen_scroll(
    looking: SwipeDirection,
    path: ((f64, f64), (f64, f64)),
) -> (String, serde_json::Value) {
    let (from, to) = path;
    (
        "/scroll-screen".to_string(),
        serde_json::json!({
            "direction": looking.as_str(),
            "fromNx": from.0, "fromNy": from.1, "toNx": to.0, "toNy": to.1
        }),
    )
}

#[tokio::test]
async fn swipe_once_moves_the_finger_the_way_the_word_says() {
    for direction in SwipeDirection::ALL {
        let (server, app) = runner().await;
        app.swipe_once(direction).await.expect("the swipe is sent");
        assert_eq!(
            asked(&server).await,
            vec![a_coordinate_swipe(direction.finger_path())],
            "swipe_once({direction}) must be one coordinate swipe along the finger's path"
        );
    }
}

#[tokio::test]
async fn scroll_screen_still_moves_the_finger_away_from_what_it_looks_for() {
    for direction in SwipeDirection::ALL {
        let (server, app) = runner().await;
        app.scroll_screen(direction)
            .await
            .expect("the scroll is sent");
        assert_eq!(
            asked(&server).await,
            vec![a_screen_scroll(
                direction,
                direction.opposite().finger_path()
            )],
            "scroll_screen({direction}) looks {direction}, so the finger goes the other way"
        );
    }
    // the meaning itself, typed once: looking down drags the finger up
    let (server, app) = runner().await;
    app.scroll_screen(SwipeDirection::Down).await.expect("sent");
    assert_eq!(
        asked(&server).await,
        vec![a_screen_scroll(
            SwipeDirection::Down,
            ((0.5, 0.7), (0.5, 0.3))
        )]
    );
}

/// The gesture a bare scroll made for each direction, read off the runner
/// before the scroll had a route of its own: where it looks, then
/// fromNx, fromNy, toNx, toNy.
const SCROLL_GESTURES: [(SwipeDirection, [f64; 4]); 4] = [
    (SwipeDirection::Up, [0.5, 0.3, 0.5, 0.7]),
    (SwipeDirection::Down, [0.5, 0.7, 0.5, 0.3]),
    (SwipeDirection::Left, [0.3, 0.5, 0.7, 0.5]),
    (SwipeDirection::Right, [0.7, 0.5, 0.3, 0.5]),
];

#[tokio::test]
async fn a_scroll_makes_the_gesture_it_always_made() {
    let mut checked = 0;
    for (looking, [from_nx, from_ny, to_nx, to_ny]) in SCROLL_GESTURES {
        let (server, app) = runner().await;
        app.scroll_screen(looking)
            .await
            .expect("the scroll is sent");
        assert_eq!(
            asked(&server).await,
            vec![(
                "/scroll-screen".to_string(),
                serde_json::json!({
                    "direction": looking.as_str(),
                    "fromNx": from_nx, "fromNy": from_ny, "toNx": to_nx, "toNy": to_ny
                }),
            )],
            "scroll_screen({looking})"
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
    let mut looked: Vec<_> = SCROLL_GESTURES.iter().map(|(d, _)| *d).collect();
    looked.dedup();
    assert_eq!(looked, SwipeDirection::ALL, "one row for each direction");
}

/// A runner on an Apple TV: it refuses a swipe by name and scrolls with
/// the remote.
async fn television() -> (Asked, App) {
    let refusal = serde_json::json!({
        "ok": false,
        "error": smix_input::tv_swipe::UNSUPPORTED_ON_PLATFORM,
        "saw": "an Apple TV has no touch screen"
    });
    app_on(
        &[
            ("/scroll-screen", yes()),
            (
                smix_input::tv_swipe::SWIPE_ROUTE,
                Answer::new("200 OK", refusal.to_string()),
            ),
        ],
        no_such_route(),
    )
}

/// An Apple TV has no touch screen: every swipe the SDK can send is
/// refused by name, and the refusal names the key press to write.
#[tokio::test]
async fn an_apple_tv_refuses_every_swipe_and_names_the_key_press() {
    use smix_input::tv_swipe::{SwipeEntry, remote_key};
    let (_server, app) = television().await;
    let mut checked = 0;
    for direction in SwipeDirection::ALL {
        let (from, to) = direction.finger_path();
        let wanted = SwipeEntry::Rust.press_key(remote_key(direction));
        for (form, refused) in [
            ("swipe_once", app.swipe_once(direction).await),
            ("swipe_at_coord", app.swipe_at_coord(from, to).await),
        ] {
            let said = refused
                .expect_err("a television takes no swipe")
                .to_prompt();
            assert!(
                said.contains("Apple TV") && said.contains("tvOS"),
                "{form}: {said}"
            );
            assert!(said.contains(&wanted), "{form} {direction}: {said}");
            checked += 1;
        }
    }
    assert_eq!(checked, 8, "two forms, four directions");
    // typed once
    let said = app.swipe_once(SwipeDirection::Up).await.unwrap_err();
    assert!(
        said.to_prompt()
            .contains("app.press_key(KeyName::ArrowDown)"),
        "{said}"
    );
}

/// A runner on a device running `os`, answering a swipe the way that
/// device's runner does.
async fn runner_on(os: DeviceOs) -> (Asked, App) {
    match os {
        DeviceOs::Tvos => television().await,
        DeviceOs::Ios | DeviceOs::Android | DeviceOs::Watchos => runner().await,
    }
}

/// The table and the entry point agree on every system: a swipe is
/// refused exactly where the table refuses it, in the table's words.
#[tokio::test]
async fn a_swipe_is_refused_exactly_where_the_table_refuses_it() {
    let path = SwipeDirection::Up.finger_path();
    let (mut sent_out, mut refused) = (0, 0);
    for os in DeviceOs::ALL {
        let name = os.name();
        let cell = verb_availability("swipe_at_norm_coord", os).expect("the swipe has a row");
        let (server, app) = runner_on(os).await;
        let answer = app.swipe_at_coord(path.0, path.1).await;
        match cell {
            Availability::Works => {
                assert!(
                    answer.is_ok(),
                    "the table says a swipe works on {name}, and its runner refused it: {answer:?}"
                );
                assert_eq!(asked(&server).await, vec![a_coordinate_swipe(path)]);
                sent_out += 1;
            }
            Availability::RefusedByName { why, instead, .. } => {
                assert!(
                    answer.is_err(),
                    "the table refuses a swipe on {name}, and its runner took it"
                );
                let said = answer.unwrap_err().to_prompt();
                assert!(
                    said.contains(why) && said.contains(instead),
                    "the refusal on {name} must say the cell's sentences: {said}"
                );
                refused += 1;
            }
        }
    }
    assert_eq!((sent_out, refused), (3, 1), "four systems, one television");
}

/// A television has no finger and still scrolls: the scroll goes out on
/// its own route, which the runner answers with the remote.
#[tokio::test]
async fn an_apple_tv_takes_a_scroll_on_the_scroll_route() {
    let mut checked = 0;
    for looking in SwipeDirection::ALL {
        let (server, app) = television().await;
        let sent = app.scroll_screen(looking).await;
        assert!(sent.is_ok(), "scroll_screen({looking}): {sent:?}");
        assert_eq!(server.methods(), ["POST /scroll-screen"]);
        assert_eq!(
            asked(&server).await,
            vec![a_screen_scroll(looking, looking.opposite().finger_path())]
        );
        checked += 1;
    }
    assert_eq!(checked, 4);
}

/// A runner brought up by an earlier smix answers the scroll route the
/// way its server answers any path it does not serve; the failure gives
/// the version the runner's `/health` reports beside this one.
#[tokio::test]
async fn a_runner_without_the_scroll_route_is_asked_its_version() {
    let health = r#"{"ok":true,"runnerVersion":"26.16.0","uptimeMs":12,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0,"wireSchema":{"supports":[1,2]}}"#;
    let (server, app) = app_on(
        &[("/health", Answer::new("200 OK", health))],
        no_such_route(),
    );
    let said = app
        .scroll_screen(SwipeDirection::Down)
        .await
        .expect_err("the runner has no such route")
        .to_prompt();
    for part in [
        "has no `/scroll-screen` route",
        "Its `/health` says it is runner 26.16.0; this smix is ",
        "`smix runner up --device <device> --app <bundle-id>`",
    ] {
        assert!(said.contains(part), "wants {part:?}: {said}");
    }
    let routes: Vec<String> = asked(&server).await.into_iter().map(|(r, _)| r).collect();
    assert_eq!(routes, ["/scroll-screen", "/health"]);
    assert_eq!(server.methods(), ["POST /scroll-screen", "GET /health"]);
}
