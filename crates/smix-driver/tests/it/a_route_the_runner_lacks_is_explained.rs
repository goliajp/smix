//! A runner answering that it has no such route is asked once what it is,
//! and the failure says what that read found: on every route, from both
//! drivers.

use smix_driver::{AndroidDriver, Driver, HttpRunnerClient, SimctlDriver, TargetLook};
use smix_error::FailureCode;
use smix_input::{KeyName, SwipeDirection};
use smix_runner_client::identity::{ANDROID_RUNNER_NAME, RunnerIdentity};

use crate::a_scroll_has_its_own_route::drivers;
use crate::plain_runner::{Answer, Asked, runner};

const OURS: &str = env!("CARGO_PKG_VERSION");

/// What the Apple runner's server answers for a path or method it does not
/// serve, as its own test reads it off the real server: a 404 and no body.
fn apple_no_such_route() -> Answer {
    Answer::new("404 Not Found", "")
}

/// The Android runner's answer for the same, as its source builds it.
fn android_no_such_route(route: &str) -> Answer {
    Answer::new(
        "501 Not Implemented",
        format!(r#"{{"error":"not_implemented","route":"{route}","method":"POST"}}"#),
    )
}

pub(crate) fn apple_health(version: &str) -> Answer {
    Answer::new(
        "200 OK",
        format!(
            r#"{{"ok":true,"runnerVersion":"{version}","uptimeMs":12,"lastRequestAtMs":0,"sessionsOpen":0,"activationsTotal":0,"wireSchema":{{"supports":[1,2]}}}}"#
        ),
    )
}

pub(crate) fn android_health(version: &str) -> Answer {
    Answer::new(
        "200 OK",
        format!(
            r#"{{"ok":true,"status":"ok","runner":"smix-android-runner","version":"{version}","runnerVersion":"{version}"}}"#
        ),
    )
}

fn ios(port: u16) -> SimctlDriver {
    SimctlDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
}

fn android(port: u16) -> AndroidDriver {
    AndroidDriver::new(HttpRunnerClient::with_base(format!(
        "http://127.0.0.1:{port}"
    )))
}

fn paths(asked: &Asked) -> Vec<String> {
    let asked = asked.lock().expect("log");
    asked.iter().map(|(path, _)| path.clone()).collect()
}

/// The Android runner's server gives one answer to a path it does not
/// know and to a known path asked with another method: every route is
/// matched on both, and what matches none falls to the one `else`.
#[test]
fn the_android_runner_answers_an_unserved_path_or_method_with_a_named_501() {
    let read = |rel: &str| {
        std::fs::read_to_string(format!(
            "{}/../../android-runner/app/src/{rel}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("the Android runner's source")
    };
    let server = read("androidTest/kotlin/dev/smix/runner/SmixHttpServer.kt");
    assert_eq!(
        server
            .matches("else -> serveNotImplemented(uri, session.method.name)")
            .count(),
        1
    );
    assert_eq!(server.matches("Response.Status.NOT_IMPLEMENTED").count(), 1);
    let routes = server.matches(r#"uri == "/"#).count();
    let with_a_method = server
        .lines()
        .filter(|l| l.contains(r#"uri == "/"#) && l.contains(r#"" && session.method == Method."#))
        .count();
    assert_eq!(routes, 43);
    assert_eq!(with_a_method, routes, "a route matched on its path alone");
    let wire = read("main/kotlin/dev/smix/runner/SessionWire.kt");
    assert_eq!(
        wire.matches(r#".put("error", "not_implemented")"#).count(),
        1
    );
}

/// What each runner's `/health` says of itself, off the source that builds
/// it, is what the client reads it as: the Android runner a name and a
/// version, the Apple runner a version and no name, and no version when
/// `smix runner up` handed it none.
#[test]
fn each_runner_s_health_is_read_as_its_source_builds_it() {
    let read = |rel: &str| {
        std::fs::read_to_string(format!("{}/../../{rel}", env!("CARGO_MANIFEST_DIR")))
            .expect("a runner's source")
    };
    let wire = read("android-runner/app/src/main/kotlin/dev/smix/runner/GestureWire.kt");
    assert_eq!(
        wire.matches(&format!(r#".put("runner", "{ANDROID_RUNNER_NAME}")"#))
            .count(),
        1
    );
    assert_eq!(wire.matches(r#".put("runnerVersion", version)"#).count(), 1);

    let route = read("swift-bridge/Sources/SmixRunnerCore/HealthRoute.swift");
    assert_eq!(
        route
            .matches(r#""runnerVersion":"\(escapedVersion)",\"#)
            .count(),
        1
    );
    assert_eq!(route.matches(r#""runner":"#).count(), 0);
    let handed_none = r#"environment["SMIX_RUNNER_VERSION"] ?? ""#;
    assert_eq!(route.matches(handed_none).count(), 1);
    let (_, after) = route.split_once(handed_none).expect("counted above");
    let (not_known, _) = after.split_once('"').expect("the string's end");
    assert!(!not_known.is_empty());
    let apple = |version: &str| {
        RunnerIdentity::from_health(&format!(r#"{{"ok":true,"runnerVersion":"{version}"}}"#))
    };
    assert_eq!(apple(not_known).version, None, "{not_known}");
    assert_eq!(apple("27.0.0").version.as_deref(), Some("27.0.0"));
}

#[tokio::test]
async fn an_android_route_other_than_scroll_says_what_health_found() {
    let (port, asked) = runner(
        &[("/health", android_health(OURS))],
        android_no_such_route("/press-key"),
    );
    let failure = android(port)
        .press_key(KeyName::Return)
        .await
        .expect_err("the runner has no such route");
    assert_eq!(failure.code, FailureCode::DriverError);
    assert!(
        failure.message.starts_with("AndroidDriver::press_key: "),
        "{}",
        failure.message
    );
    assert_eq!(
        failure.hint.as_deref(),
        Some(
            format!(
                "the runner answered that it has no `/press-key` route: the answer its server \
                 gives for a path, or a method on a path, that it does not serve. Its `/health` \
                 says it is runner {OURS}, the same version as this smix: this runner build \
                 does not serve `/press-key`."
            )
            .as_str()
        )
    );
    assert_eq!(paths(&asked), ["/press-key", "/health"], "one read, after");
    assert_eq!(asked.methods(), ["POST /press-key", "GET /health"]);
}

#[tokio::test]
async fn an_android_foreground_says_what_health_found() {
    let (port, asked) = runner(
        &[("/health", android_health("26.16.0"))],
        android_no_such_route("/foreground"),
    );
    let failure = android(port)
        .foreground("com.example.app")
        .await
        .expect_err("the runner has no such route");
    assert_eq!(failure.code, FailureCode::DriverError);
    let hint = failure.hint.as_deref().expect("a hint");
    assert!(
        hint.starts_with("the runner answered that it has no `/foreground` route: ")
            && hint.contains("Its `/health` says it is runner 26.16.0; this smix is "),
        "{hint}"
    );
    assert_eq!(paths(&asked), ["/foreground", "/health"], "one read, after");
}

#[tokio::test]
async fn an_android_scroll_that_failed_otherwise_reports_as_other_android_gestures_do() {
    let mut checked = 0;
    for (status, body) in [
        (
            "500 Internal Server Error",
            r#"{"error":"internal_error","message":"boom"}"#,
        ),
        // read through the Apple driver's table this one is APP_NOT_RUNNING
        (
            "500 Internal Server Error",
            r#"{"ok":false,"error":"snapshot_unavailable","reason":"not-running"}"#,
        ),
        ("404 Not Found", r#"{"ok":false,"error":"not_found"}"#),
    ] {
        let (port, asked) = runner(
            &[("/health", android_health(OURS))],
            Answer::new(status, body),
        );
        let failure = android(port)
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await
            .expect_err("the scroll failed");
        assert_eq!(failure.code, FailureCode::DriverError, "{body}");
        assert!(
            failure
                .message
                .starts_with("AndroidDriver::scroll_screen: "),
            "{}",
            failure.message
        );
        assert_eq!(failure.hint, None, "{body}");
        assert_eq!(paths(&asked), ["/scroll-screen"], "nothing else is asked");
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn an_ios_driver_on_an_android_runner_s_port_is_told_which_runner_answered() {
    let (port, asked) = runner(
        &[("/health", android_health(OURS))],
        android_no_such_route("/press-key"),
    );
    let driver = ios(port);
    let selector = smix_selector::Selector::Text {
        text: smix_selector::Pattern::text("Email"),
        modifiers: smix_selector::Modifiers::default(),
    };
    // a device button: a keyboard key asks /keyboard-state first
    let mut said = vec![driver.press_key(KeyName::Home).await.unwrap_err()];
    // a clear reads the tree for its field first; a focused fill asks /fill
    let cleared = driver
        .clear(
            &selector,
            &smix_driver::TypedAsk::default(),
            None,
            TargetLook::usual(),
        )
        .await;
    said.push(cleared.unwrap_err());
    let focused = smix_selector::Selector::Focused {
        focused: smix_selector::True(true),
    };
    said.push(
        driver
            .fill(
                &focused,
                "a",
                &smix_driver::TypedAsk::default(),
                None,
                false,
            )
            .await
            .unwrap_err(),
    );
    for failure in &said {
        assert_eq!(failure.code, FailureCode::DriverError);
        let hint = failure.hint.as_deref().expect("a hint");
        assert!(
            hint.ends_with(
                "Its `/health` says it is the Android runner (`smix-android-runner`), and this \
                 command is driving it as an Apple device. Name the device with \
                 `--device <serial>`, or pass `--platform android`."
            ),
            "{hint}"
        );
        assert!(!hint.contains("older"), "{hint}");
    }
    assert_eq!(said.len(), 3);
    let mut asked = paths(&asked);
    // the clear's two reads of the tree go out together, in either order
    asked[2..4].sort();
    let key = ["/press-key", "/health"];
    let tree = ["/probe/tree", "/tree", "/health"];
    assert_eq!(asked, [&key[..], &tree, &["/fill", "/health"]].concat());
}

#[tokio::test]
async fn a_runner_of_another_version_is_given_both_versions_on_both_platforms() {
    let mut checked = 0;
    for (platform, health, no_route) in [
        ("ios", apple_health("26.16.0"), apple_no_such_route()),
        (
            "android",
            android_health("26.16.0"),
            android_no_such_route("/scroll-screen"),
        ),
    ] {
        let (port, asked) = runner(&[("/health", health)], no_route);
        let [ios, android] = drivers(port);
        let (_, driver) = if platform == "ios" { ios } else { android };
        let failure = driver
            .scroll_screen(&SwipeDirection::Down.screen_scroll())
            .await
            .expect_err("the runner has no such route");
        assert_eq!(failure.code, FailureCode::DriverError);
        let hint = failure.hint.as_deref().expect("a hint");
        let on = if platform == "ios" {
            ""
        } else {
            " --platform android"
        };
        assert!(
            hint.ends_with(&format!(
                "Its `/health` says it is runner 26.16.0; this smix is {OURS}. Bring up the \
                 runner this smix ships: `smix runner down --device <device>`, then \
                 `smix runner up --device <device>{on} --app <bundle-id>`, and run the step \
                 again."
            )),
            "{platform}: {hint}"
        );
        assert_eq!(paths(&asked), ["/scroll-screen", "/health"], "{platform}");
        checked += 1;
    }
    assert_eq!(checked, 2);
}

#[tokio::test]
async fn a_health_read_that_fails_is_said_in_the_failure() {
    let (port, asked) = runner(&[], apple_no_such_route());
    let failure = ios(port)
        .press_key(KeyName::Home)
        .await
        .expect_err("the runner has no such route");
    let hint = failure.hint.as_deref().expect("a hint");
    assert!(
        hint.contains(
            "Asking its `/health` what it is failed (runner /health returned status 404: ), \
             so the cause is not known. It may be"
        ),
        "{hint}"
    );
    assert_eq!(paths(&asked), ["/press-key", "/health"]);
}
