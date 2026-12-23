//! What `hide-keyboard` says of the keyboard it told to go.

use crate::outcome::{Fields, Verified};
use smix_driver::Driver;
use smix_driver::keyboard_left::{self, KeyboardLeft, has_keyboard};
use smix_error::Cause;
use smix_runner_wire::ReadValue;
use std::time::Duration;

/// Whether a software keyboard shows.
#[derive(serde::Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Keyboard {
    keyboard: bool,
}
impl Fields for Keyboard {}

/// Whether the tree holds a keyboard at one read; `None` when it could
/// not be read.
pub(crate) async fn keyboard_now(d: &dyn Driver) -> Option<Keyboard> {
    let tree = d.tree(None).await.ok()?;
    Some(Keyboard {
        keyboard: has_keyboard(&tree),
    })
}

/// The tree, read after the keyboard was told to go until it holds no
/// keyboard or a read begun `within` later still does.
pub(crate) async fn keyboard_left(
    d: &dyn Driver,
    within: Duration,
) -> (Option<Keyboard>, Verified) {
    let left = keyboard_left::keyboard_left(d, within).await;
    match &left {
        KeyboardLeft::Gone { .. } => (
            Some(Keyboard { keyboard: false }),
            Verified::read_as_asked(&left),
        ),
        KeyboardLeft::Stayed { reads, over } => (
            Some(Keyboard { keyboard: true }),
            Verified::differs(
                Cause::Device,
                ReadValue::of(true.into()),
                keyboard_left::stayed(*reads, *over),
            ),
        ),
        KeyboardLeft::Unread(why) => (None, Verified::unread(why.clone())),
    }
}
