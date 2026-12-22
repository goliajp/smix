//! A clickable layer laid over a label at the label's own size is, by the
//! rule that judges where a press landed, the label itself. A press there
//! went in and was right before the tree carried a drawing order, and still
//! goes in.

use std::time::Duration;

use serde_json::json;
use smix_driver::{AndroidDriver, Driver};
use smix_selector::{Modifiers, Pattern, Selector};

use crate::a_button_under_a_later_sibling_is_not_touched::{
    app_window, node, runner_showing, touches,
};
use crate::plain_runner::Asked;

/// A label and, over the whole of it, an unnamed layer that takes touches.
fn labelled_box() -> (AndroidDriver, Asked) {
    let at = [440, 1100, 200, 140];
    let mut label = node("android.widget.TextView", "", at, &[]);
    label["text"] = json!("Due date");
    label["drawingOrder"] = json!(1);
    let mut layer = node("android.view.View", "", at, &[]);
    layer["drawingOrder"] = json!(2);
    layer["takesTouches"] = json!(true);
    let tree = app_window(&[label, layer]);
    runner_showing(move |_| tree.clone(), "")
}

fn due_date() -> Selector {
    Selector::Text {
        text: Pattern::text("Due date"),
        modifiers: Modifiers::default(),
    }
}

#[tokio::test]
async fn a_tap_goes_in() {
    let (driver, asked) = labelled_box();
    let tapped = driver.tap_for(&due_date(), None, Duration::ZERO).await;
    tapped.unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
}

#[tokio::test]
async fn a_double_tap_goes_in() {
    let (driver, asked) = labelled_box();
    let tapped = driver.double_tap(&due_date(), None, Duration::ZERO).await;
    tapped.unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
}

#[tokio::test]
async fn a_long_press_goes_in() {
    let (driver, asked) = labelled_box();
    let hold = Duration::from_millis(500);
    let pressed = driver
        .long_press_for(&due_date(), hold, None, Duration::ZERO)
        .await;
    pressed.unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!(touches(&asked), 1, "{:?}", asked.methods());
}
