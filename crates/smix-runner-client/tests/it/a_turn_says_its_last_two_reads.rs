//! A runner that turned the device and read it otherwise answers its last
//! read and the one before it. A runner that does not say the earlier one
//! is read as before, with that read absent.

use crate::plain_runner::{Answer, runner};
use smix_runner_client::{HttpRunnerClient, RunnerTransportError, Turn, TurnAnswer};

fn answering(body: &str) -> HttpRunnerClient {
    let (port, _) = runner(
        &[("/set-orientation", Answer::new("200 OK", body))],
        Answer::new("200 OK", r#"{"ok":true}"#),
    );
    HttpRunnerClient::with_base(format!("http://127.0.0.1:{port}"))
}

#[tokio::test]
async fn an_ios_turn_read_otherwise_carries_both_reads() {
    let mut checked = 0;
    for (said, previous) in [
        (r#","previousRead":"faceUp""#, Some("faceUp".to_string())),
        ("", None),
    ] {
        let body =
            format!(r#"{{"ok":false,"orientation":"landscapeLeft","read":"portrait"{said}}}"#);
        let answer = answering(&body).turn_answer("landscapeLeft").await;
        let expected = TurnAnswer::ReadOtherwise {
            read: "portrait".into(),
            previous,
        };
        assert_eq!(answer.expect("a read, not a failure"), expected);
        checked += 1;
    }
    assert_eq!(checked, 2);
}

#[tokio::test]
async fn an_android_turn_read_otherwise_carries_both_rotations() {
    let mut checked = 0;
    for (said, rotation, previous) in [
        (r#""rotation":0,"previousRotation":3"#, Some(0), Some(3)),
        (r#""rotation":0"#, Some(0), None),
        // the runner's word for no look that finished
        (r#""rotation":-1"#, None, None),
    ] {
        let body = format!(
            r#"{{"ok":false,"status":"rotation_did_not_take","orientation":"landscapeLeft",{said},"error":"rotation_did_not_take","saw":"w"}}"#
        );
        let turn = answering(&body).turn("landscapeLeft").await;
        let expected = Turn::ReadOtherwise {
            saw: "w".into(),
            rotation,
            previous,
        };
        assert_eq!(turn.expect("a read, not a failure"), expected);
        checked += 1;
    }
    assert_eq!(checked, 3);
}

#[tokio::test]
async fn only_a_rotation_that_did_not_take_is_a_turn_read_otherwise() {
    let taken = answering(r#"{"ok":true,"status":"ok","orientation":"portrait","rotation":0}"#);
    assert_eq!(taken.turn("portrait").await.expect("turned"), Turn::Read);
    let named = answering(r#"{"ok":false,"error":"bad_orientation","saw":"got 'sideways'"}"#);
    assert!(matches!(
        named.turn("sideways").await,
        Err(RunnerTransportError::RefusedNaming { kind, .. }) if kind == "bad_orientation"
    ));
    let unnamed = answering(r#"{"ok":false}"#);
    assert!(matches!(
        unnamed.turn("portrait").await,
        Err(RunnerTransportError::Refused { .. })
    ));
}
