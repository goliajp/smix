//! What `smix_press_key` answers once the key has gone, and
//! `smix_hide_keyboard` once the keyboard was told to go.

use crate::read_back::{ReadBack, failed_data};
use crate::tap_report;
use rmcp::ErrorData as McpError;
use rmcp::model::CallToolResult;
use smix_driver::keyboard_left::{LEAVES_WITHIN, keyboard_left};
use smix_sdk::looked::ReadOnceAt;
use smix_sdk::{App, KeyAsked, KeyRead};

/// Press `asked`, named `key` by the caller, and say how it was sent and
/// what was read around it.
pub async fn press(app: &App, asked: &KeyAsked, key: &str) -> Result<CallToolResult, McpError> {
    let pressed = app
        .press_key_saying(asked, key.trim())
        .await
        .map_err(|e| McpError::internal_error(e.to_prompt(), None))?;
    let (sent, read) = match pressed {
        KeyRead::Key(pressed) => (
            format!(" (sent as: {})", pressed.sent_as.as_str()),
            ReadBack::of_key(Some(&*pressed)).looked(pressed.looked),
        ),
        KeyRead::Back(back) => (String::new(), ReadBack::of_back(&back)),
        KeyRead::Nothing => (String::new(), ReadBack::of_key(None)),
    };
    tap_report::acted("smix_press_key", format!("pressed: {key}{sent}"), &read)
}

/// Tell the keyboard to go, and say whether the tree still holds one.
pub async fn hide_keyboard(app: &App) -> Result<CallToolResult, McpError> {
    const VERB: &str = "smix_hide_keyboard";
    app.hide_keyboard().await.map_err(|e| {
        let data = failed_data(VERB, e.cause, None);
        McpError::internal_error(e.to_prompt(), Some(data.into()))
    })?;
    let read = ReadBack::of_keyboard(&keyboard_left(app.driver(), LEAVES_WITHIN).await);
    Ok(tap_report::read_once(
        tap_report::acted(VERB, "keyboard told to go", &read)?,
        &read,
        ReadOnceAt::HideKeyboard,
        app.driver().platform(),
    ))
}
