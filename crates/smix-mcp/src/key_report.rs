//! What `smix_press_key` answers once the key has gone.

use crate::read_back::{self, ReadBack};
use crate::tap_report;
use rmcp::model::CallToolResult;
use smix_input::KeyName;
use smix_sdk::{App, ExpectationFailure, KeyAsked};

/// Press `asked`, named `key` by the caller, and say how it was sent and
/// what was read around it.
pub async fn press(
    app: &App,
    asked: &KeyAsked,
    key: &str,
) -> Result<CallToolResult, ExpectationFailure> {
    let pressed = app.press_key_saying(asked, key.trim()).await?;
    let sent = pressed.as_ref().map_or(String::new(), |p| {
        format!(" (sent as: {})", p.sent_as.as_str())
    });
    let read = match (&pressed, asked) {
        // Android sends back to the runner's back, whose answer is not read here
        (None, KeyAsked::Key(KeyName::Back)) => ReadBack::unread(read_back::BACK),
        _ => ReadBack::of_key(pressed.as_ref()),
    };
    Ok(tap_report::acted(
        format!("pressed: {key}{sent}"),
        &read.looked(pressed.as_ref().and_then(|p| p.looked)),
    ))
}
