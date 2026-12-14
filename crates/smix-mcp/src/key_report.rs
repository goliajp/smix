//! What `smix_press_key` answers once the key has gone.

use crate::read_back::ReadBack;
use crate::tap_report;
use rmcp::model::CallToolResult;
use smix_sdk::{App, ExpectationFailure, KeyAsked, KeyRead};

/// Press `asked`, named `key` by the caller, and say how it was sent and
/// what was read around it.
pub async fn press(
    app: &App,
    asked: &KeyAsked,
    key: &str,
) -> Result<CallToolResult, ExpectationFailure> {
    let (sent, read) = match app.press_key_saying(asked, key.trim()).await? {
        KeyRead::Key(pressed) => (
            format!(" (sent as: {})", pressed.sent_as.as_str()),
            ReadBack::of_key(Some(&*pressed)).looked(pressed.looked),
        ),
        KeyRead::Back(back) => (String::new(), ReadBack::of_back(&back)),
        KeyRead::Nothing => (String::new(), ReadBack::of_key(None)),
    };
    Ok(tap_report::acted(format!("pressed: {key}{sent}"), &read))
}
