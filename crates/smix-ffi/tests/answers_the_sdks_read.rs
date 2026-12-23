//! The JSON this library answers, held to the copies the Swift and Kotlin
//! SDK tests read.
//!
//! An SDK test that writes its own stand-in JSON only shows that the SDK
//! agrees with itself. Here the real calls answer over loopback HTTP, and
//! the SDK suites read those bytes. After a deliberate change of an answer,
//! run this with `SMIX_WRITE_FFI_ANSWERS=1` and look at what the SDK suites
//! say about the new bytes.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use smix_ffi::driving::{SmixDriver, SmixSession};
use smix_ffi::{resolve_selector, resolve_selector_count, resolve_selector_labels, screen_unread};

#[path = "../../smix-runner-client/tests/it/plain_runner.rs"]
mod plain_runner;
use plain_runner::Answer;

/// What the Android runner sends for a screen with a field, a checkbox and
/// a button.
const SCREEN: &str = r#"{"rawType":"android.view.WindowRoot","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"unreadableWindows":0,"children":[{"rawType":"android.widget.FrameLayout","bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"window":{"kind":"application","focused":true,"layer":0,"package":"com.example.app"},"children":[{"rawType":"android.widget.EditText","role":"textField","identifier":"email_field","label":"Email","placeholderValue":"type here","bounds":{"x":0,"y":106,"w":1080,"h":118},"enabled":true,"selected":false,"hasFocus":true,"visible":true,"children":[]},{"rawType":"android.widget.CheckBox","role":"checkBox","identifier":"terms_box","label":"Terms","bounds":{"x":0,"y":400,"w":1080,"h":126},"enabled":true,"selected":false,"checked":true,"hasFocus":false,"visible":true,"children":[]},{"rawType":"android.widget.Button","role":"button","identifier":"submit_button","label":"Submit","text":"SUBMIT","bounds":{"x":0,"y":694,"w":1080,"h":126},"enabled":true,"selected":false,"hasFocus":false,"visible":true,"children":[]}]}]}"#;

const SESSIONS: &str = r#"{"sessions":[{"sessionId":"s-1","bundleId":"com.example.app","openedAtMs":1000,"lastActivatedAtMs":2000,"interactiveNamedIds":["email_field"]}]}"#;

const POPUPS: &str = r#"{"popups":[{"id":"popup-1","type":"alert","source":"com.android.permissioncontroller","title":"Allow Example to take pictures?","body":"","buttons":[{"id":"allow","label":"While using the app","role":"default","dangerous":false,"outcomeHint":"grants the camera permission"},{"id":"deny","label":"Don't allow","role":"cancel"}]}]}"#;

async fn driver_and_session() -> (Arc<SmixDriver>, Arc<SmixSession>) {
    let (port, _asked) = plain_runner::runner(
        &[
            (
                "/session/open",
                Answer::new("200 OK", r#"{"sessionId":"s-1","ok":true}"#),
            ),
            ("/tree", Answer::new("200 OK", SCREEN)),
            ("/session/list", Answer::new("200 OK", SESSIONS)),
            ("/system-popups", Answer::new("200 OK", POPUPS)),
        ],
        Answer::new("404 Not Found", ""),
    );
    let driver = SmixDriver::new(port);
    let session = driver
        .open_session("com.example.app".into(), None)
        .await
        .expect("session opens");
    (driver, session)
}

/// What `tree` answers is what the resolver takes: the SDKs hand the string
/// from one to the other unread.
#[tokio::test]
async fn the_resolver_finds_a_named_node_in_the_tree_the_driver_answers() {
    let (driver, _session) = driver_and_session().await;
    let tree = driver.tree(None).await.expect("tree");
    let email = r#"{"id":"email_field"}"#.to_string();

    assert_eq!(
        resolve_selector(tree.clone(), email.clone()).expect("resolves"),
        ["email_field"]
    );
    assert_eq!(
        resolve_selector_count(tree.clone(), email.clone()).expect("counts"),
        1
    );
    assert_eq!(
        resolve_selector_labels(tree, email).expect("reads labels"),
        ["Email"]
    );
}

#[tokio::test]
async fn the_sdk_tests_read_what_the_library_answers() {
    let (driver, session) = driver_and_session().await;
    let answers = [
        ("tree.json", driver.tree(None).await),
        ("sessions.json", driver.list_sessions(None).await),
        ("popups.json", session.system_popups(None).await),
    ];
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let copies: [PathBuf; 2] = [
        "swift-bridge/Tests/SmixSDKTests/fixtures/ffi",
        "android-runner/sdk/src/test/resources/ffi",
    ]
    .map(|dir| repo.join(dir));
    let write = std::env::var_os("SMIX_WRITE_FFI_ANSWERS").is_some();

    let mut compared = 0;
    for (name, answer) in answers {
        let answer = answer.expect(name);
        for dir in &copies {
            let copy = dir.join(name);
            if write {
                std::fs::create_dir_all(dir).expect("the copies' directory");
                std::fs::write(&copy, &answer).expect("the copy is written");
            }
            let held = std::fs::read_to_string(&copy)
                .unwrap_or_else(|e| panic!("{}: {e}", copy.display()));
            assert_eq!(held, answer, "{}", copy.display());
            compared += 1;
        }
    }
    assert_eq!(compared, 6);
}

const NODE: &str = r#""bounds":{"x":0,"y":0,"w":1080,"h":2400},"enabled":true,"selected":false,"hasFocus":false,"visible":true"#;

/// The two trees read right after the element was found (reduced): the
/// status bar's window alone, with the clock or with nothing read in it.
fn status_bar_only(inside: &str) -> String {
    format!(
        r#"{{"rawType":"android.view.WindowRoot",{NODE},"unreadableWindows":0,"children":[{{"rawType":"android.widget.FrameLayout",{NODE},"window":{{"kind":"system","package":"com.android.systemui","focused":false,"layer":0}},"children":[{inside}]}}]}}"#
    )
}

#[test]
fn a_count_of_zero_says_nothing_on_a_tree_without_the_app() {
    let clock = format!(
        r#"{{"rawType":"android.widget.TextView","identifier":"clock","text":"4:47",{NODE},"children":[]}}"#
    );
    for tree in [status_bar_only(&clock), status_bar_only("")] {
        let said = screen_unread(tree.clone()).expect("the tree decodes");
        assert!(
            said.as_deref()
                .is_some_and(|s| s.contains("com.android.systemui")),
            "{said:?} for {tree}"
        );
    }
    let ios = format!(
        r#"{{"rawType":"application","identifier":"com.example.app",{NODE},"children":[]}}"#
    );
    let probe = format!(r#"{{"rawType":"SemanticsRoots",{NODE},"children":[]}}"#);
    for tree in [ios, probe, SCREEN.to_owned()] {
        assert_eq!(
            screen_unread(tree.clone()).expect("the tree decodes"),
            None,
            "{tree}"
        );
    }
}
