//! After a keyboard was told to go, the tree is read until it holds none, or
//! until the time given is up.

use smix_driver::keyboard_left::{KeyboardLeft, keyboard_left};
use std::time::Duration;

use crate::a_scroll_has_its_own_route::drivers;
use crate::plain_runner::{Answer, Asked, runner};

fn tree(keyboard: bool) -> Answer {
    let one = |raw: &str, children: serde_json::Value| {
        serde_json::json!({
            "rawType": raw, "enabled": true, "selected": false, "hasFocus": false,
            "visible": true, "bounds": {"x": 0.0, "y": 0.0, "w": 402.0, "h": 226.0},
            "children": children
        })
    };
    let children = if keyboard {
        serde_json::json!([one("keyboard", serde_json::json!([]))])
    } else {
        serde_json::json!([])
    };
    Answer::new("200 OK", one("application", children).to_string())
}

fn trees_read(asked: &Asked) -> usize {
    let methods = asked.methods();
    methods.iter().filter(|m| *m == "GET /tree").count()
}

#[tokio::test]
async fn a_keyboard_gone_at_the_third_read_is_gone_after_three() {
    let mut walked = 0;
    for which in [0, 1] {
        let paths = [true, true, false].map(|up| ("/tree", tree(up)));
        let (port, asked) = runner(&paths, Answer::new("404 Not Found", ""));
        let (platform, driver) = &drivers(port)[which];
        let left = keyboard_left(driver.as_ref(), Duration::from_secs(10)).await;
        assert_eq!(left, KeyboardLeft::Gone { reads: 3 }, "{platform}");
        assert_eq!(trees_read(&asked), 3, "{platform}");
        walked += 1;
    }
    assert_eq!(walked, 2);
}

#[tokio::test]
async fn a_keyboard_in_every_read_stayed_for_the_time_given() {
    let within = Duration::from_millis(300);
    for which in [0, 1] {
        let (port, asked) = runner(&[("/tree", tree(true))], Answer::new("404 Not Found", ""));
        let (platform, driver) = &drivers(port)[which];
        let KeyboardLeft::Stayed { reads, over } = keyboard_left(driver.as_ref(), within).await
        else {
            panic!("{platform}: the keyboard was in every tree");
        };
        assert!(over >= within, "{platform}: {over:?}");
        assert!(reads >= 2, "{platform}: one read is not a wait");
        assert_eq!(trees_read(&asked), reads as usize, "{platform}");
    }
}

#[tokio::test]
async fn a_tree_that_could_not_be_read_says_why() {
    for which in [0, 1] {
        let refused = Answer::new("500 Internal Server Error", "{}");
        let (port, _asked) = runner(&[], refused);
        let (platform, driver) = &drivers(port)[which];
        let left = keyboard_left(driver.as_ref(), Duration::ZERO).await;
        let KeyboardLeft::Unread(why) = left else {
            panic!("{platform}: no tree was read: {left:?}");
        };
        let begins = "the screen could not be read after the keyboard was told to go: ";
        assert!(why.starts_with(begins), "{platform}: {why}");
        assert!(why.len() > begins.len(), "{platform}: {why}");
    }
}
