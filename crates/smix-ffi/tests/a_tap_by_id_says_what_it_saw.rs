//! A tap by id reaches the Swift and Kotlin SDKs as what the runner's last
//! look saw: `NOT_VISIBLE` for an element it saw and reported not
//! hittable, `SCREEN_NOT_READ` for a time that ran out before any look was
//! read, and `false` for nothing seen or no word, as before.

use smix_ffi::driving::{DriveError, SmixDriver};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::Answer;

#[tokio::test]
async fn tap_by_id_reads_what_the_last_look_saw() {
    for (body, refused) in [
        (
            r#"{"ok":false,"lookedMs":5012,"seen":"not-hittable"}"#,
            Some(("NOT_VISIBLE", "not hittable after 5012 ms")),
        ),
        (
            r#"{"ok":false,"lookedMs":5012,"seen":"not-hittable","stillMoving":true}"#,
            Some(("NOT_VISIBLE", "still moving after 5012 ms")),
        ),
        (
            r#"{"ok":false,"lookedMs":5012,"timeRanOut":true}"#,
            Some((
                "SCREEN_NOT_READ",
                "ran out after 5012 ms before a look was read",
            )),
        ),
        (r#"{"ok":false,"lookedMs":5012,"seen":"nothing"}"#, None),
        (
            r#"{"ok":false,"lookedMs":5012,"seen":"nothing","timeRanOut":true}"#,
            None,
        ),
        (r#"{"ok":false,"lookedMs":12}"#, None),
    ] {
        let (port, _) = plain_runner::runner(
            &[
                (
                    "/session/open",
                    Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
                ),
                ("/tap-by-id", Answer::new("200 OK", body)),
            ],
            Answer::new("404 Not Found", ""),
        );
        let session = SmixDriver::new(port)
            .open_session("com.example.app".to_string(), None)
            .await
            .expect("session opens");
        let tapped = session
            .tap_by_id("arrive-press".to_string(), 5000, None)
            .await;
        match (tapped, refused) {
            (Err(DriveError::Transport { code, detail, .. }), Some((want, said))) => {
                assert_eq!(code.as_deref(), Some(want), "{body}");
                assert!(detail.contains(said), "{detail}");
            }
            (Ok(false), None) => {}
            (other, _) => panic!("{body}: {other:?}"),
        }
    }
}
