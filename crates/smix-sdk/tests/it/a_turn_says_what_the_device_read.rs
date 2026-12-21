//! The flow step `setOrientation` on an iPhone or iPad reads the device's
//! orientation back: the runner answers what it read, and a turn that did
//! not read as asked fails with the orientation the device reported.

use crate::plain_runner::{Answer, Asked};
use smix_sdk::{App, Cause, HttpRunnerClient, MaestroOrientation, SimctlClient, SimctlDriver};

const TURN: &str = "/set-orientation";

/// An app whose runner answers every turn with `answer`.
fn app_answering(answer: &str) -> (Asked, App) {
    let (port, asked) = crate::plain_runner::runner(
        &[(TURN, Answer::new("200 OK", answer))],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    let mut client = HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"));
    client.set_session_id("test-session");
    (
        asked,
        App::new(SimctlDriver::new(client), SimctlClient::new()),
    )
}

fn turns(asked: &Asked) -> usize {
    asked
        .lock()
        .expect("log")
        .iter()
        .filter(|(p, _)| p == TURN)
        .count()
}

#[tokio::test]
async fn a_turn_the_device_read_otherwise_fails_naming_what_it_read() {
    let (asked, app) = app_answering(
        r#"{"ok":false,"orientation":"landscapeLeft","read":"portrait","previousRead":"portrait"}"#,
    );
    let failed = app
        .set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect_err("a turn that read portrait is not a turn to landscape");
    assert_eq!(turns(&asked), 1, "the turn was sent once");
    assert!(
        failed.message.contains("portrait"),
        "the failure names the orientation the device reported: {}",
        failed.message
    );
    assert_eq!(
        failed.cause,
        Cause::Device,
        "the device reported another orientation: {}",
        failed.message
    );
}

#[tokio::test]
async fn a_turn_the_device_read_as_asked_passes() {
    let (asked, app) =
        app_answering(r#"{"ok":true,"orientation":"landscapeLeft","read":"landscapeLeft"}"#);
    app.set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect("a turn read as asked passes");
    assert_eq!(turns(&asked), 1, "the turn was sent once");
}

#[tokio::test]
async fn a_refusal_from_a_runner_that_reads_nothing_back_reads_as_before() {
    let (_, app) = app_answering(r#"{"ok":false}"#);
    let failed = app
        .set_orientation(MaestroOrientation::LandscapeLeft)
        .await
        .expect_err("ok:false is a failed turn");
    assert!(
        failed.message.contains("the action did not happen"),
        "{}",
        failed.message
    );
    assert_eq!(failed.cause, Cause::Smix, "{}", failed.message);
}
