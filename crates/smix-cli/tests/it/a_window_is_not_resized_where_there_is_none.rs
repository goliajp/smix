//! An iOS window has no host resize command. The Android comparison
//! ensures the listener would see one if the CLI sent it.

use super::a_json_answer_is_one_object::object;
use super::a_scope_is_taken_in_turn::{machine, smix, text};
use super::an_act_is_read_back::{ok, result_of, window};
use super::plain_runner::runner;

#[test]
fn a_window_is_not_resized_where_there_is_none() {
    let machine = machine("window-resize-platform");
    let (ios_port, ios) = runner(&[("/window-size", window(true, 800, 600))], ok());
    let refused = smix(
        &machine,
        &[
            "window-size",
            "800x600",
            "--platform",
            "ios",
            "--runner-port",
            &ios_port.to_string(),
            "--json",
        ],
    )
    .env_remove("SMIX_RUNNER_PORT")
    .env_remove("SMIX_DEVICE")
    .output()
    .expect("smix runs");
    assert_eq!(refused.status.code(), Some(1), "{}", text(&refused));
    let failure = object(&refused, "the iOS window-size refusal");
    assert_eq!(failure["ok"], false, "{failure}");
    assert_eq!(failure["cause"], "flow", "{failure}");
    let message = failure["message"].as_str().expect("failure message");
    assert!(
        message.contains(
            "IosDriver::set_window_size: resizing an app's window to 800x600 dp is Android-only \
             (a desktop window); XCUITest on iOS has no call that sizes an app's window."
        ),
        "{message}"
    );
    let ios_paths = ios.methods();
    println!("iOS runner requests: {ios_paths:?}");
    assert!(
        ios_paths
            .iter()
            .all(|path| !path.ends_with(" /window-size")),
        "{ios_paths:?}"
    );

    let (android_port, android) = runner(&[("/window-size", window(true, 800, 600))], ok());
    let result = result_of(
        &machine,
        &["window-size", "800x600", "--platform", "android"],
        android_port,
    );
    assert_eq!(result["verified"], true, "{result}");
    assert_eq!(
        android
            .methods()
            .iter()
            .filter(|path| path.ends_with(" /window-size"))
            .count(),
        1,
        "{:?}",
        android.methods()
    );
}
