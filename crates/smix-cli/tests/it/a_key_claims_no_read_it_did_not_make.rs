//! `smix press-key`'s sentence for back and for an ordinary key, whole, on
//! each platform: it says what was read around the key, and nothing that
//! was not read.

use super::a_scope_is_taken_in_turn::machine;
use super::an_act_is_read_back::{ok, result_of, settled};
use super::plain_runner::{Answer, runner};

/// What every key on Android but back, and every key but a device button
/// and back on a runner that reports no keyboard state, answers.
const NOTHING_READ: &str = "a device button, a key on Android and a key on a device whose runner \
     reports no keyboard state leave nothing that can be read; on an iPhone or iPad the focused \
     element is read before and after the key";

#[test]
fn an_ordinary_key_says_nothing_was_read() {
    let m = machine("key-nothing-read");
    let (port, asked) = runner(&[], ok());
    let said = result_of(&m, &["press-key", "down", "--platform", "android"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], NOTHING_READ, "{said}");
    assert_eq!(asked.methods(), ["POST /press-key"]);

    let no_state = ("/keyboard-state", Answer::new("404 Not Found", ""));
    let (port, asked) = runner(&[no_state], ok());
    let said = result_of(&m, &["press-key", "down", "--platform", "ios"], port);
    assert_eq!(said["verified"], false, "{said}");
    assert_eq!(said["why"], NOTHING_READ, "{said}");
    assert_eq!(asked.methods(), ["GET /keyboard-state", "POST /press-key"]);
    std::fs::remove_dir_all(&m).unwrap();
}

/// back is pressed through the runner's back on either platform, and the
/// runner's answer is what the result says.
#[test]
fn back_says_what_the_runner_saw() {
    let m = machine("key-back-read");
    let cases = [
        (Some("titleChanged"), None),
        (Some("screenChanged"), None),
        (
            Some("noIdentity"),
            Some(
                "the runner did not see the screen change after the back press: it settled by \
                 noIdentity",
            ),
        ),
        (
            None,
            Some("the runner did not say what it saw after the back press"),
        ),
    ];
    let mut walked = 0;
    for (by, why) in cases {
        for platform in ["android", "ios"] {
            let (port, asked) = runner(&[("/back", settled(by))], ok());
            let said = result_of(&m, &["press-key", "back", "--platform", platform], port);
            assert_eq!(
                said["verified"],
                why.is_none(),
                "{by:?} on {platform}: {said}"
            );
            match why {
                Some(why) => assert_eq!(said["why"], why, "{by:?} on {platform}: {said}"),
                None => assert!(said["why"].is_null(), "{by:?} on {platform}: {said}"),
            }
            assert_eq!(asked.methods(), ["POST /back"], "{by:?} on {platform}");
            walked += 1;
        }
    }
    assert_eq!(walked, 8);
    std::fs::remove_dir_all(&m).unwrap();
}
